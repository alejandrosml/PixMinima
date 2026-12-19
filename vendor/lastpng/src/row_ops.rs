fn sample_step(len: usize) -> usize {
    // An odd step helps catch regularly spaced edges such as 32-pixel RGB stripes.
    if len >= 4096 { 127 } else { 63 }
}

pub(crate) mod scalar {
    pub(super) fn ultrafast_scores<const AVERAGE: bool>(
        row: &[u8],
        above: &[u8],
        bpp: usize,
    ) -> [u64; 4] {
        let mut scores = [0u64; 4];
        for start in (bpp..=row.len() - 16).step_by(super::sample_step(row.len())) {
            for i in start..start + 16 {
                let a = row[i - bpp];
                let b = above[i];
                let c = above[i - bpp];
                let avg = ((u16::from(a) + u16::from(b)) / 2) as u8;
                for (k, (score, pred)) in scores
                    .iter_mut()
                    .zip([a, b, avg, crate::paeth(a, b, c)])
                    .enumerate()
                {
                    if !AVERAGE && k == 2 {
                        continue;
                    }
                    let diff = (row[i].wrapping_sub(pred) as i8).unsigned_abs();
                    *score += u64::from(diff.leading_zeros());
                }
            }
        }
        scores
    }

    pub(crate) fn filter_paeth(
        data: &[u8],
        above: &[u8],
        left: &[u8],
        upper_left: &[u8],
        dst: &mut [u8],
    ) {
        assert_eq!(dst.len(), data.len());
        assert_eq!(dst.len(), above.len());
        assert_eq!(dst.len(), left.len());
        assert_eq!(dst.len(), upper_left.len());
        for (i, v) in dst.iter_mut().enumerate() {
            {
                *v = data[i].wrapping_sub(crate::paeth(left[i], above[i], upper_left[i]));
            }
        }
    }

    #[inline]
    pub(crate) fn is_bilevel(data: &[u8]) -> bool {
        data.iter().all(|&v| v == 0 || v == 255)
    }
}

pub(crate) use scalar::{filter_paeth, is_bilevel};

macro_rules! with_paeth {
    (|$filter:ident| $body:block) => {{
        let $filter = $crate::row_ops::filter_paeth;
        $body
    }};
}
pub(crate) use with_paeth;

pub(crate) fn all_bilevel(rows: &[&[u8]]) -> bool {
    rows.iter().all(|row| is_bilevel(row))
}

#[derive(Clone, Copy)]
pub(crate) enum UltrafastFilters {
    Fast,
    All,
    WithoutAverage,
    Paeth,
}

pub(crate) fn filter_ultrafast(
    dst: &mut [u8],
    row: &[u8],
    above: &[u8],
    bpp: usize,
    fallback: u8,
    zero: &[u8],
    mode: UltrafastFilters,
) {
    if row == above {
        dst[0] = 2;
        dst[1..].fill(0);
        return;
    }
    let filter = ultrafast_filter(row, above, bpp, fallback, mode);
    dst[0] = filter;
    let above = if above.is_empty() { zero } else { above };
    with_paeth!(|paeth| {
        crate::filter_span(row, above, bpp, filter, 0, &mut dst[1..], &paeth);
    });
}

// Inspired by fpnge's per-row predictor selection (https://github.com/veluca93/fpnge).
// Sample 16-byte windows along the row.
// Leading zeros reward small signed residuals.
fn ultrafast_filter(
    row: &[u8],
    above: &[u8],
    bpp: usize,
    fallback: u8,
    mode: UltrafastFilters,
) -> u8 {
    if above.is_empty() || row.len() < bpp + 16 {
        return fallback;
    }
    use scalar::ultrafast_scores;
    let totals = match mode {
        UltrafastFilters::Paeth => return 4,
        UltrafastFilters::WithoutAverage => ultrafast_scores::<false>(row, above, bpp),
        UltrafastFilters::All => ultrafast_scores::<true>(row, above, bpp),
        UltrafastFilters::Fast => {
            let mut scores = ultrafast_scores::<true>(row, above, bpp);
            // Prefer vertical copies when noisy samples on flat regions nearly tie.
            if bpp == 4 {
                scores[1] += scores[1] / 100;
            }
            scores
        }
    };
    let mut best = usize::from(fallback - 1);
    for k in 0..4 {
        if totals[k] > totals[best] {
            best = k;
        }
    }
    best as u8 + 1
}

#[test]
fn fast_and_ultrafast_detect_edges_between_rgb_stripes() {
    let row = std::array::from_fn::<_, 768, _>(|i| 20 + (i / 96) as u8 * 24);
    let above = row.map(|v| v - 1);
    for mode in [
        UltrafastFilters::Fast,
        UltrafastFilters::All,
        UltrafastFilters::WithoutAverage,
    ] {
        assert_eq!(ultrafast_filter(&row, &above, 3, 2, mode), 4);
    }
}

#[test]
fn fast_prefers_up_on_nearly_identical_rgba_rows() {
    let row = [10; 260];
    let mut above = row;
    above[4] = 9;
    assert_eq!(
        ultrafast_filter(&row, &above, 4, 2, UltrafastFilters::All),
        1
    );
    assert_eq!(
        ultrafast_filter(&row, &above, 4, 2, UltrafastFilters::Fast),
        2
    );
}

#[test]
fn ultrafast_selects_predictors_for_mixed_rows() {
    for bpp in [1, 2, 3, 4, 6, 8] {
        // Paeth predicts the flat prefix from the left and the textured suffix from above.
        let above: Vec<_> = (0..257)
            .map(|i| if i < 32 { 0 } else { (i * 73 + 17) as u8 })
            .collect();
        for filter in 1..=4 {
            let mut row = vec![0u8; above.len()];
            for i in 0..row.len() {
                let a = i.checked_sub(bpp).map_or(0, |x| row[x]);
                let b = above[i];
                row[i] = match filter {
                    1 => 91,
                    2 => b,
                    3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                    _ if i < 32 => 1,
                    _ => b,
                };
            }
            let encode = |mode| {
                let mut encoded = vec![0; row.len() + 1];
                filter_ultrafast(&mut encoded, &row, &above, bpp, 2, &[], mode);
                encoded
            };
            let encoded = encode(UltrafastFilters::All);
            assert_eq!(encoded[0], filter, "bpp={bpp}");
            assert!(encoded[1 + bpp..].iter().all(|&v| v == 0));
            if matches!(bpp, 3 | 4) {
                assert_eq!(encode(UltrafastFilters::Fast), encoded);
            }
            assert_ne!(encode(UltrafastFilters::WithoutAverage)[0], 3);
            // Identical rows still use Up even when the band selects Paeth.
            assert_eq!(
                encode(UltrafastFilters::Paeth)[0],
                if filter == 2 { 2 } else { 4 }
            );
        }
    }
}
