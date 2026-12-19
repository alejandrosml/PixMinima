//! Fast length-only path for the fork's sampled Huffman cost.
//! Preserve the reference tie break and fall back for depth-limited trees.
#![forbid(unsafe_code)]
use std::cmp::Reverse;
use std::collections::BinaryHeap;

// Return (weighted number of bits excluding the dummy, alphabet size).
// The original writer remains authoritative when we return None.
pub(crate) fn price(hist: &[u32; 256]) -> Option<(u64, u64)> {
    // A lower frequency wins. For equal frequencies, larger symbol ID wins.
    let mut heap = BinaryHeap::with_capacity(257);
    for (id, &n) in hist.iter().enumerate() {
        if n != 0 {
            heap.push((Reverse(u64::from(n)), id, 0_u8));
        }
    }
    let symbols = heap.len() as u64;
    if symbols == 0 {
        return None;
    }
    heap.push((Reverse(1), 256, 0));
    let mut coded = 0;
    let mut dummy_root = 256;
    let mut dummy_depth = 0;
    while heap.len() > 1 {
        let (Reverse(a), ia, da) = heap.pop()?;
        let (Reverse(b), ib, db) = heap.pop()?;
        let depth = 1 + da.max(db);
        if depth > 16 {
            return None;
        }
        if ia == dummy_root || ib == dummy_root {
            dummy_root = ia;
            dummy_depth += 1;
        }
        coded += a + b;
        heap.push((Reverse(a + b), ia, depth));
    }
    if dummy_depth != u64::from(heap.peek()?.2) {
        return None;
    }
    Some((coded - dummy_depth, symbols))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn length_compatible_with_emitted_table() {
        let mut state = 97_u32;
        for size in 1..=160 {
            for spread in [1, 3, 10, 250, 1_000_000] {
                let mut freq = [0; 256];
                for i in 0..size {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    freq[(i * 13 + 19) % 256] = 1 + state % spread;
                }
                let h = crate::huffman::build_huff_table(&freq);
                if let Some((bits, n)) = price(&freq) {
                    let actual: u64 = freq
                        .iter()
                        .zip(h.codes)
                        .map(|(&f, (_, l))| u64::from(f) * u64::from(l))
                        .sum();
                    assert_eq!((bits, n), (actual, h.values.len() as u64));
                }
            }
        }
    }

    #[test]
    fn pathological_tree_uses_original_builder() {
        let mut freq = [0; 256];
        for (i, n) in freq.iter_mut().take(24).enumerate() {
            *n = 1_u32 << i;
        }
        assert_eq!(price(&freq), None);
    }
}
