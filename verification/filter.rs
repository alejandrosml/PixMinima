//! Independent integer specification for the production RGBA8 filter selector.
//! Only the verifier needs expression attributes for the loop invariants.
#![feature(proc_macro_hygiene)]

#[cfg(not(verus_keep_ghost))]
compile_error!("Expected Verus to enable the proof annotations");

use vstd::prelude::*;

#[path = "../crates/compute/src/cpu/filter.rs"]
mod filter;

verus! {

pub open spec fn distance(a: int, b: int) -> int {
    if a >= b { a - b } else { b - a }
}

// PNG 3, §9.4. Compare the three neighbors to p using strict improvement.
// The first closest neighbor wins in the order left, top, corner.
pub open spec fn png_paeth(left: int, top: int, corner: int) -> int {
    let p = left + top - corner;
    let best = if distance(p, top) < distance(p, left) { top } else { left };
    if distance(p, corner) < distance(p, best) { corner } else { best }
}

// Magnitude of a signed byte difference equals distance on a ring of 256.
pub open spec fn residual(value: int, predicted: int) -> int {
    let d = distance(value, predicted);
    if d > 128 { 256 - d } else { d }
}

pub open spec fn prediction(j: int, left: int, top: int, corner: int) -> int {
    if j == 0 { 0 }
    else if j == 1 { left }
    else if j == 2 { top }
    else if j == 3 { (left + top) / 2 }
    else { png_paeth(left, top, corner) }
}

// Each byte uses the same channel in the pixel immediately to its left.
// Missing neighbors at the start of the row contribute zero.
pub open spec fn total(row: &[u8], prev: &[u8], count: int, j: int) -> int
    decreases count,
{
    if count <= 0 {
        0
    } else {
        let k = count - 1;
        let left = if k < 4 { 0int } else { row[k - 4] as int };
        let corner = if k < 4 { 0int } else { prev[k - 4] as int };
        let p = prediction(j, left, prev[k] as int, corner);
        total(row, prev, k, j) + residual(row[k] as int, p)
    }
}

// Spell out the five indexes so the solver can unfold each recursive sum.
pub open spec fn exact(scores: [u32; 5], row: &[u8], prev: &[u8], count: int) -> bool {
    &&& scores[0] == total(row, prev, count, 0)
    &&& scores[1] == total(row, prev, count, 1)
    &&& scores[2] == total(row, prev, count, 2)
    &&& scores[3] == total(row, prev, count, 3)
    &&& scores[4] == total(row, prev, count, 4)
}

}
