//! Exact AC costs for the *sampled* planner only, no entropy writer replacement.
//! The emitted scans still use the original sparse symbol walkers.
#![forbid(unsafe_code)]

use super::SparseAc;

pub(crate) const LEVELS: usize = 6;

pub(crate) struct CostIndex {
    // Each bit denotes one zigzag position. Bit 0 (DC) is always zero.
    significant: [Vec<u64>; LEVELS],
    category: Vec<[u8; 64]>,
}

impl CostIndex {
    pub(crate) fn new(ac: &SparseAc) -> Self {
        let n = ac.block_count();
        let mut significant = std::array::from_fn(|_| vec![0_u64; n]);
        let mut category = vec![[0; 64]; n];
        for (i, range) in ac.offsets.windows(2).enumerate() {
            for &(pos, value) in &ac.entries[range[0] as usize..range[1] as usize] {
                let size = super::category(i32::from(value));
                category[i][usize::from(pos)] = size;
                for layer in significant.iter_mut().take(usize::from(size)) {
                    layer[i] |= 1_u64 << pos;
                }
            }
        }
        Self {
            significant,
            category,
        }
    }

    pub(crate) fn stats(
        &self,
        start: usize,
        end: usize,
        al: u8,
        refine: bool,
    ) -> ([u32; 256], u64) {
        debug_assert!(1 <= start && start <= end && end <= 63);
        let last = 1_u64 << end;
        let mask = (u64::MAX << start) & (u64::MAX >> (63 - end));
        let plane = &self.significant[usize::from(al)];
        let mut counts = Counts::default();
        if refine {
            let previous = &self.significant[usize::from(al) + 1];
            for (&now, &old) in plane.iter().zip(previous) {
                let mut new = (now ^ old) & mask;
                let mut corrections = old & mask;
                // One bit per significant coefficient: a sign for a new one
                // or a correction for an old one. Only new ones emit symbols.
                counts.payload += u64::from((now & mask).count_ones());
                let ends_in_zeros = new & last == 0;
                if new != 0 {
                    counts.flush();
                    let mut next = start as u32;
                    while new != 0 {
                        let pos = new.trailing_zeros();
                        new &= new - 1;
                        let earlier = (1_u64 << pos) - 1;
                        let protected = (corrections & earlier).count_ones();
                        corrections &= !earlier;
                        counts.symbol(pos - next - protected, 1);
                        next = pos + 1;
                    }
                }
                counts.finish_block(ends_in_zeros);
            }
        } else {
            for (i, &now) in plane.iter().enumerate() {
                let mut new = now & mask;
                let ends_in_zeros = new & last == 0;
                if new != 0 {
                    counts.flush();
                    let mut next = start as u32;
                    while new != 0 {
                        let pos = new.trailing_zeros();
                        new &= new - 1;
                        let width = self.category[i][pos as usize] - al;
                        counts.payload += u64::from(width);
                        counts.symbol(pos - next, width);
                        next = pos + 1;
                    }
                }
                counts.finish_block(ends_in_zeros);
            }
        }
        counts.flush();
        (counts.hist, counts.payload)
    }
}

struct Counts {
    hist: [u32; 256],
    eob: u32,
    payload: u64,
}

impl Default for Counts {
    fn default() -> Self {
        Self {
            hist: [0; 256],
            eob: 0,
            payload: 0,
        }
    }
}

impl Counts {
    #[inline]
    fn symbol(&mut self, run: u32, length: u8) {
        if run >= 16 {
            self.hist[0xf0] += run >> 4;
        }
        self.hist[((run as usize & 15) << 4) | usize::from(length)] += 1;
    }

    #[inline]
    fn finish_block(&mut self, has_eob: bool) {
        self.eob += u32::from(has_eob);
        if self.eob == 32767 {
            self.flush();
        }
    }

    #[inline]
    fn flush(&mut self) {
        if self.eob != 0 {
            let width = self.eob.ilog2();
            self.hist[(width << 4) as usize] += 1;
            self.payload += u64::from(width);
            self.eob = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{for_each_ac_band_symbol_sparse, for_each_ac_refine_symbol_sparse};
    use super::*;

    fn check(ac: &SparseAc, index: &CostIndex, start: usize, end: usize, al: u8, refine: bool) {
        let (mut oracle, mut bits) = ([0_u32; 256], 0_u64);
        let mut record = |sym: Option<u8>, size: u8, _: u16| {
            if let Some(s) = sym {
                oracle[usize::from(s)] += 1;
            }
            bits += u64::from(size);
        };
        if refine {
            for_each_ac_refine_symbol_sparse(ac, start, end, al, record);
        } else {
            for_each_ac_band_symbol_sparse(ac, start, end, al, |s, n, v| record(Some(s), n, v));
        }
        assert_eq!(
            index.stats(start, end, al, refine),
            (oracle, bits),
            "band {start}..={end}, Al={al}, refinement={refine}"
        );
    }

    #[test]
    fn all_intervals_all_planes() {
        let mut ac = SparseAc {
            entries: vec![],
            offsets: vec![0],
        };
        let mut state = 0x87654321_u32;
        for i in 0..96 {
            for k in 1..64 {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let value = match i % 8 {
                    0 => 0,
                    1 => 1,
                    2 => -1,
                    3 => (state >> 16) as i16,
                    4 => (state % 7) as i16 - 3,
                    5 if k == 63 => 1,
                    6 if k % 16 == 1 => -32,
                    7 if state.is_multiple_of(19) => ((state >> 22) as i16) - 512,
                    _ => 0,
                };
                if value != 0 {
                    ac.entries.push((k, value));
                }
            }
            ac.offsets.push(ac.entries.len() as u32);
        }
        let index = CostIndex::new(&ac);
        for start in 1..64 {
            for end in start..64 {
                for al in 0..6 {
                    check(&ac, &index, start, end, al, false);
                    if al < 5 {
                        check(&ac, &index, start, end, al, true);
                    }
                }
            }
        }
    }

    #[test]
    fn eob_flush_boundary_with_corrections() {
        for count in [32766, 32767, 32768, 65535] {
            let ac = SparseAc {
                entries: vec![(63, -32); count],
                offsets: (0..=count as u32).collect(),
            };
            let index = CostIndex::new(&ac);
            check(&ac, &index, 1, 63, 0, true);
            check(&ac, &index, 1, 62, 1, false);
        }
    }
}
