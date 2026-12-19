//! RGBA8 row kernel shared by the CPU implementation and verification/filter.rs.
//! The contracts disappear in normal Cargo builds.
#[cfg(verus_keep_ghost)]
use super::*;

// Keep the absolute value visible to Verus. All Paeth differences fit in ±510.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires v > i16::MIN,
    ensures result as int == distance(v as int, 0),
))]
#[inline]
fn magnitude(v: i16) -> i16 {
    if v < 0 { -v } else { v }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result as int == png_paeth(left as int, top as int, corner as int),
))]
#[inline]
fn paeth(left: u8, top: u8, corner: u8) -> u8 {
    let a = i16::from(left);
    let b = i16::from(top);
    let c = i16::from(corner);
    let dx = magnitude(b - c);
    let dy = magnitude(a - c);
    let dz = magnitude(a + b - 2 * c);
    if dx <= dy && dx <= dz {
        left
    } else if dy <= dz {
        top
    } else {
        corner
    }
}

// Negate in the byte domain before widening. The residual -128 contributes 128.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result <= 128,
        result as int == residual(value as int, prediction as int),
))]
#[inline]
fn score(value: u8, prediction: u8) -> u32 {
    let delta = value.wrapping_sub(prediction);
    if delta < 128 {
        u32::from(delta)
    } else {
        u32::from(0u8.wrapping_sub(delta))
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    requires forall|j: int| 0 <= j < 5 ==> old(scores)[j] <= u32::MAX - 128,
    ensures forall|j: int| 0 <= j < 5 ==> #[trigger] final(scores)[j] == old(scores)[j]
        + residual(value as int, prediction(j, left as int, top as int, corner as int)),
))]
#[inline]
fn add(scores: &mut [u32; 5], value: u8, left: u8, top: u8, corner: u8) {
    let mean = ((i16::from(left) + i16::from(top)) / 2) as u8;
    let predictions = [0, left, top, mean, paeth(left, top, corner)];
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            forall|j: int| 0 <= j < 5 ==> old(scores)[j] <= u32::MAX - 128,
            forall|j: int| 0 <= j < i ==> #[trigger] scores[j]
                == old(scores)[j] + residual(value as int, predictions[j] as int),
            forall|j: int| i <= j < 5 ==> scores[j] == old(scores)[j],
    ))]
    for i in 0..5 {
        scores[i] += score(value, predictions[i]);
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result < 5,
        forall|i: int| 0 <= i < 5 ==> scores[result as int] <= scores[i],
        forall|i: int| 0 <= i < result as int ==> scores[result as int] < scores[i],
))]
#[inline]
fn choose(scores: &[u32; 5]) -> u8 {
    let mut best = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            0 <= best < i <= 5,
            forall|j: int| 0 <= j < i ==> scores[best as int] <= scores[j],
            forall|j: int| 0 <= j < best ==> scores[best as int] < scores[j],
    ))]
    for i in 1..5 {
        if scores[i] < scores[best] {
            best = i;
        }
    }
    best as u8
}

// choose_rows admits widths 1..=32_768. Each RGBA8 pixel occupies four bytes.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        4 <= row.len() <= 131_072,
        row.len() == prev.len(),
    ensures
        result < 5,
        forall|j: int| 0 <= j < 5 ==>
            total(row, prev, row.len() as int, result as int)
                <= #[trigger] total(row, prev, row.len() as int, j),
        forall|j: int| 0 <= j < result as int ==>
            total(row, prev, row.len() as int, result as int)
                < #[trigger] total(row, prev, row.len() as int, j),
))]
#[inline]
pub(super) fn select_row(row: &[u8], prev: &[u8]) -> u8 {
    let mut scores = [0; 5];
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            4 <= row.len() <= 131_072, row.len() == prev.len(),
            forall|j: int| 0 <= j < 5 ==> scores[j] <= i * 128,
            exact(scores, row, prev, i as int),
    ))]
    for i in 0..4 {
        add(&mut scores, row[i], 0, prev[i], 0);
    }
    // A separate interior loop lets the compiler vectorize across channels.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            4 <= row.len() <= 131_072, row.len() == prev.len(),
            forall|j: int| 0 <= j < 5 ==> scores[j] <= i * 128,
            exact(scores, row, prev, i as int),
    ))]
    for i in 4..row.len() {
        add(&mut scores, row[i], row[i - 4], prev[i], prev[i - 4]);
    }
    choose(&scores)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_preserve_png_order() {
        assert_eq!(paeth(0, 3, 2), 0);
        assert_eq!(paeth(3, 0, 2), 0);
        assert_eq!(choose(&[9, 3, 3, 7, 3]), 1);
        assert_eq!(choose(&[u32::MAX; 5]), 0);
    }

    #[test]
    fn every_byte_residual_matches_signed_arithmetic() {
        for value in 0..=u8::MAX {
            for prediction in 0..=u8::MAX {
                let signed = value.wrapping_sub(prediction) as i8;
                assert_eq!(score(value, prediction), u32::from(signed.unsigned_abs()));
            }
        }
    }

    #[test]
    fn maximum_width_at_maximum_residual() {
        let row = vec![128; 4 * 32_768];
        let zeros = vec![0; row.len()];
        // Each None/Up residual has magnitude 128. Sub and Paeth tie for first.
        assert_eq!(select_row(&row, &zeros), 1);
    }

    #[test]
    fn exhaustive_paeth() {
        for a in 0..=255_i32 {
            for b in 0..=255_i32 {
                for c in 0..=255_i32 {
                    let p = a + b - c;
                    let best = if (p - b).abs() < (p - a).abs() { b } else { a };
                    let expected = if (p - c).abs() < (p - best).abs() {
                        c
                    } else {
                        best
                    };
                    assert_eq!(
                        i32::from(paeth(a as u8, b as u8, c as u8)),
                        expected,
                        "left={a}, top={b}, corner={c}"
                    );
                }
            }
        }
    }
}
