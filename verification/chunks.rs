//! Bounds of one DEFLATE search, using the shipping Rust arithmetic.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[cfg(not(verus_keep_ghost))]
compile_error!("Expected Verus to enable the proof annotations");

use vstd::prelude::*;

#[path = "../vendor/zenzop/src/deflate/chunks/window.rs"]
mod window;

verus! {

use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_mod_bound};
use vstd::arithmetic::mul::lemma_mul_inequality;

// For nonempty input, ceil(total / size) = 1 + (total - 1) / size.
// This implies the precondition of bounds for every admitted chunk index.
proof fn valid_start(total: int, size: int, index: int)
    requires
        total > 0,
        size > 0,
        0 <= index < 1 + (total - 1) / size,
    ensures
        0 <= index * size < total,
{
    lemma_fundamental_div_mod(total - 1, size);
    lemma_mod_bound(total - 1, size);
    lemma_mul_inequality(0, index, size);
    lemma_mul_inequality(index, (total - 1) / size, size);
}

// A complete chunk ends at the next start. Only the last one can
// reach the end of the input, including a final chunk of exactly size.
proof fn last_chunk(total: int, size: int, index: int)
    requires
        total > 0,
        size > 0,
        0 <= index < 1 + (total - 1) / size,
    ensures
        index * size + size == (index + 1) * size,
        (index * size + size >= total) <==> (index == (total - 1) / size),
{
    assert(index * size + size == (index + 1) * size) by (nonlinear_arith);
    if index < (total - 1) / size {
        valid_start(total, size, index + 1);
        assert(index * size + size < total);
    } else {
        lemma_fundamental_div_mod(total - 1, size);
        lemma_mod_bound(total - 1, size);
        assert(index == (total - 1) / size);
        assert(index * size == size * index) by (nonlinear_arith);
        assert(total - 1 == size * index + (total - 1) % size);
        assert(index * size + size >= total);
    }
}

}
