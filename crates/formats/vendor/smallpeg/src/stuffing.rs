//! JPEG escapes every FF entropy byte with a zero byte. Swapping equal-length
//! Huffman symbols leaves all bit offsets and coded lengths unchanged, but can
//! remove escapes. Optimize the sampled bytes; the caller measures the complete
//! scan and accepts the alternate table only when its output is actually smaller.

use crate::huffman::HuffTable;

#[derive(Clone, Copy)]
struct Field {
    byte: u32,
    read_shift: u8,
    write_shift: u8,
    mask: u8,
}

impl Field {
    fn bits(self, code: u16) -> u8 {
        (((code >> self.read_shift) as u8) << self.write_shift) & self.mask
    }
}

pub(super) struct Sample {
    bytes: Vec<u8>,
    at: usize,
    max: usize,
    possible: [u16; 17],
    fields: [Vec<Field>; 256],
}

impl Sample {
    pub(super) fn new() -> Self {
        Self {
            bytes: Vec::new(),
            at: 0,
            max: 32_768,
            possible: [u16::MAX; 17],
            fields: std::array::from_fn(|_| Vec::new()),
        }
    }

    pub(super) fn extended(table: &HuffTable) -> Self {
        let mut possible = [0u16; 17];
        for &(code, width) in &table.codes {
            possible[usize::from(width)] |= code;
        }
        Self {
            max: 262_144,
            possible,
            ..Self::new()
        }
    }

    pub(super) fn finish(&mut self) {
        let padding = (8 - self.at % 8) % 8;
        self.push(None, 255, padding as u8);
    }

    // Only use a DC permutation when the whole entropy segment was examined.
    pub(super) fn dc(mut self, table: &HuffTable) -> Option<HuffTable> {
        self.finish();
        if self.bytes.len() >= self.max {
            return None;
        }
        self.improve(table)
    }

    pub(super) fn push(&mut self, symbol: Option<u8>, code: u16, mut length: u8) {
        let possible = self.possible[usize::from(length)];
        while length > 0 && self.at / 8 < self.max {
            let byte = self.at / 8;
            let available = 8 - (self.at % 8) as u8;
            let used = available.min(length);
            length -= used;
            let shift = available - used;
            let f = Field {
                byte: byte as u32,
                read_shift: length,
                write_shift: shift,
                mask: (((1_u16 << used) - 1) as u8) << shift,
            };
            if byte == self.bytes.len() {
                self.bytes.push(0);
            }
            self.bytes[byte] |= f.bits(code);
            // A fixed zero prevents this byte from becoming FF under
            // any same-length code permutation. Only potentially all-one
            // fields need to participate in the pair-exchange search.
            if let Some(s) = symbol
                && f.bits(possible) == f.mask
            {
                self.fields[s as usize].push(f);
            }
            self.at += usize::from(used);
        }
    }

    // Only the bytes containing a field of this symbol can change. A byte
    // touched more than once contributes the net difference across its edits.
    fn set(&mut self, symbol: u8, code: u16) -> i32 {
        let mut difference = 0;
        for &f in &self.fields[symbol as usize] {
            let old = self.bytes[f.byte as usize];
            let updated = (old & !f.mask) | f.bits(code);
            difference += i32::from(updated == 255) - i32::from(old == 255);
            self.bytes[f.byte as usize] = updated;
        }
        difference
    }

    pub(super) fn improve(mut self, original: &HuffTable) -> Option<HuffTable> {
        if self.bytes.len() < 64 {
            return None;
        }
        let mut table = original.clone();
        let mut changed = false;
        // Successive strictly improving pair exchanges terminate; two sweeps
        // cap work even when many symbols have the same nominal length.
        for _ in 0..2 {
            let mut improved = false;
            for i in 0..table.values.len() {
                for j in i + 1..table.values.len() {
                    let (a, b) = (table.values[i], table.values[j]);
                    let (ca, la) = table.codes[a as usize];
                    let (cb, lb) = table.codes[b as usize];
                    if la != lb {
                        break;
                    }
                    if self.fields[a as usize].is_empty() && self.fields[b as usize].is_empty() {
                        continue;
                    }
                    let delta = self.set(a, cb) + self.set(b, ca);
                    if delta < 0 {
                        table.values.swap(i, j);
                        table.codes[a as usize] = (cb, la);
                        table.codes[b as usize] = (ca, lb);
                        improved = true;
                        changed = true;
                    } else {
                        self.set(a, ca);
                        self.set(b, cb);
                    }
                }
            }
            if !improved {
                break;
            }
        }
        changed.then_some(table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::huffman::build_huff_table;

    #[test]
    fn fixed_zero_pruning_matches_full_sample() {
        let mut state = 0x7f21_e421_u32;
        let mut next = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            state
        };
        for alphabet in [2, 4, 9, 20, 40] {
            let mut hist = [0; 256];
            for n in hist.iter_mut().take(alphabet) {
                *n = 1 + next() % 101;
            }
            let table = build_huff_table(&hist);
            let mut full = Sample::extended(&table);
            full.possible.fill(u16::MAX);
            let mut sparse = Sample::extended(&table);
            for _ in 0..7000 {
                let symbol = (next() as usize % alphabet) as u8;
                let (code, n) = table.codes[usize::from(symbol)];
                let raw = next() as u16;
                let length = (next() % 12) as u8;
                for sample in [&mut full, &mut sparse] {
                    sample.push(Some(symbol), code, n);
                    sample.push(None, raw, length);
                }
            }
            full.finish();
            sparse.finish();
            assert_eq!(full.bytes, sparse.bytes);
            let codes = |s: Sample| s.improve(&table).map(|t| t.codes);
            assert_eq!(codes(full), codes(sparse));
        }
    }

    #[test]
    fn prefix_limit_and_padding() {
        let table = build_huff_table(&{
            let mut h = [0; 256];
            h[..16].fill(1);
            h
        });
        let mut sample = Sample::extended(&table);
        sample.push(None, 0x7f, 7);
        sample.finish();
        assert_eq!(sample.bytes, [0xff]);
        sample.max = 2;
        sample.push(None, 0x1234, 16);
        assert_eq!(sample.bytes, [0xff, 0x12]);
        assert!(sample.dc(&table).is_none());
    }
}
