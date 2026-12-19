//! Minimum sum of absolute signed residuals, using the five PNG predictors.

// Verus sets verus_keep_ghost when checking this module outside Cargo.
#[allow(unexpected_cfgs, reason = "Verus-only contracts in filter.rs")]
mod filter;

pub(super) fn rows(input: &[u8], width: usize) -> Vec<u8> {
    let stride = width * 4;
    let zeros = vec![0; stride];
    let mut prev = zeros.as_slice();
    let mut selected = Vec::with_capacity(input.len() / stride);
    for row in input.chunks_exact(stride) {
        selected.push(filter::select_row(row, prev));
        prev = row;
    }
    selected
}
