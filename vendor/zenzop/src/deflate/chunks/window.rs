//! Arithmetic shared with PixMinima's Verus harness.
#[cfg(verus_keep_ghost)]
use super::*;

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        size > 0,
        (index as int) * (size as int) < total,
    ensures
        result.0 <= result.1 < result.2 <= total,
        result.1 as int == (index as int) * (size as int),
        result.1 as int - result.0 as int == if result.1 < window { result.1 as int } else { window as int },
        result.2 as int == if (result.1 as int + size as int) < total {
            result.1 as int + size as int
        } else {
            total as int
        },
))]
#[inline]
pub(super) fn bounds(
    total: usize,
    index: usize,
    size: usize,
    window: usize,
) -> (usize, usize, usize) {
    let start = index * size;
    let history = if start < window { 0 } else { start - window };
    let end = if size < total - start {
        start + size
    } else {
        total
    };
    (history, start, end)
}

// Keep precisely the low bits before the first stored block's padding.
// The suffix starts at LEN, including when there was no local padding.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        bits < 8,
        pos <= bytes.len(),
        bits != 0 ==> pos < bytes.len(),
    ensures
        pos <= result.1 <= bytes.len(),
        0 <= 8 * result.1 as int - (8 * pos as int + bits as int) < 8,
        bits == 0 ==> result.0 == 0,
        bits != 0 ==> result.0 == (bytes[pos as int] as u32) % (1u32 << bits),
))]
#[inline]
pub(super) fn split(bytes: &[u8], pos: usize, bits: u32) -> (u32, usize) {
    if bits == 0 {
        return (0, pos);
    }
    let byte = u32::from(bytes[pos]);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(1u32 << bits > 0) by (bit_vector)
            requires bits < 8;
        assert((byte & (((1u32 << bits) - 1) as u32)) == byte % (1u32 << bits)) by (bit_vector)
            requires bits < 8;
    }
    let mask = (1u32 << bits) - 1;
    (byte & mask, pos + 1)
}
