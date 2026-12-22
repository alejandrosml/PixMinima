//! Predict DEFLATE lengths, never pixels. One candidate competes with the
//! verified incumbent. Neither head is trusted for fidelity or final size.
use super::{
    filters::{Samples, filter},
    inflate,
    photo_features::{N, Scratch},
};
use lastpng_deflate::{Level, Options, compress};
use std::sync::OnceLock;

const WEIGHTS: &[u8; 4824] = include_bytes!("../models/cost.f32le");

fn affine<const IN: usize, const OUT: usize>(
    input: &[f64; IN],
    weights: &mut &[f64],
) -> [f64; OUT] {
    let (matrix, rest) = weights.split_at(IN * OUT);
    let (bias, tail) = rest.split_at(OUT);
    *weights = tail;
    let mut output = std::array::from_fn(|i| bias[i]);
    for (&x, row) in input.iter().zip(matrix.as_chunks::<OUT>().0) {
        for (sum, &w) in output.iter_mut().zip(row) {
            *sum += x * w;
        }
    }
    output
}

// The first head learns a residual relative to the zero-order entropy.
// The second estimates scalar Extra's cost minus the Zopfli cost, in bits/byte.
fn predict(x: [f64; N]) -> [f64; 2] {
    static MODEL: OnceLock<[f64; 1206]> = OnceLock::new();
    let w = MODEL.get_or_init(|| {
        let chunks = WEIGHTS.as_chunks::<4>().0;
        std::array::from_fn(|i| f64::from(f32::from_le_bytes(chunks[i])))
    });
    let y: [f64; N] = std::array::from_fn(|i| ((x[i] - w[i]) / w[N + i]).clamp(-5., 5.));
    let mut tail = &w[2 * N..];
    let relu = |v: f64| v.max(0.);
    let hidden = affine::<N, 32>(&y, &mut tail).map(relu);
    let hidden = affine::<32, 16>(&hidden, &mut tail).map(relu);
    let [correction, delta] = affine::<16, 2>(&hidden, &mut tail);
    debug_assert!(tail.is_empty());
    [x[0] + correction, delta]
}

// TIFF strips, ZIP composites, EXR blocks and compressed container members
// arrive after their own predictors. Use only a few byte windows, without
// assuming dimensions or a color space. Never skip the existing encoder.
pub(super) fn alternate(data: &[u8], best: usize) -> Option<Vec<u8>> {
    if !(6144..=16 * 1024 * 1024).contains(&data.len()) || best <= 64 {
        return None;
    }
    let n = data.len().min(16384);
    let mut stats = Scratch::new();
    let count = (data.len() / n).clamp(1, 3);
    let mut delta = 0.;
    for i in 0..count {
        let begin = (data.len() - n) * (2 * i + 1) / (2 * count);
        delta += predict(stats.features(&data[begin..begin + n]))[1];
    }
    if delta >= 0.025 * count as f64 {
        return None;
    }
    let proposal =
        std::panic::catch_unwind(|| compress(data, Level::Extra, Options::default())).ok()?;
    (proposal.len() < best && inflate(&proposal, data.len()).ok()? == data).then_some(proposal)
}

pub(super) fn eligible(samples: &Samples, compressed: usize) -> bool {
    let h = samples.header;
    let n = samples.bytes.len();
    !h.interlaced
        && h.depth == 8
        && matches!(h.color, 2 | 6)
        && h.width >= 256
        && h.height >= 256
        && h.width * h.channels() < 32768
        && n >= 1024 * 1024
        && compressed >= n / 8
}

// Training strips have no preceding dictionary. Use the predicted cost for
// the first band only. Once the parser has real context, let it choose using
// matches in the last 32 KiB instead of charging an isolated-band cost again.
pub(super) fn layout(
    samples: &Samples,
    seed: &[u8],
    stop: super::trials::Stop<'_>,
) -> Option<Vec<u8>> {
    use lastpng_deflate::internals::BandProbe;
    let h = samples.header;
    let width = h.width * h.channels();
    let stride = width + 1;
    if !eligible(samples, seed.len()) || seed.len() != stride * h.height {
        return None;
    }
    let lines = (12288 / stride).max(1);
    let mut planes = vec![0; 5 * lines * stride];
    let mut options = vec![0; 5 * stride];
    let mut result = Vec::with_capacity(seed.len());
    let mut probe = BandProbe::new();
    let mut history = Vec::new();
    for first in (0..h.height).step_by(lines) {
        if stop.cancelled() {
            return None;
        }
        let n = lines.min(h.height - first);
        let mut scores = [0.; 5];
        for (kind, plane) in planes.chunks_exact_mut(lines * stride).enumerate() {
            let trial = &mut plane[..n * stride];
            for (i, dest) in trial.chunks_exact_mut(stride).enumerate() {
                let pos = (first + i) * width;
                let prev = &samples.bytes[pos.saturating_sub(width)..pos];
                let row = &samples.bytes[pos..pos + width];
                dest[0] = kind as u8;
                filter(kind as u8, h.bpp(), row, prev, &mut dest[1..]);
            }
        }
        if first == 0 {
            let mut stats = Scratch::new();
            for (score, trial) in scores.iter_mut().zip(planes.chunks_exact(lines * stride)) {
                *score = predict(stats.features(&trial[..n * stride]))[0].clamp(0., 8.);
            }
        }
        for i in 0..n {
            for (plane, dest) in planes
                .chunks_exact(lines * stride)
                .zip(options.chunks_exact_mut(stride))
            {
                dest.copy_from_slice(&plane[i * stride..(i + 1) * stride]);
            }
            probe.trim_history(&mut history);
            let (winner, _) = probe.select(
                &mut history,
                &options,
                stride,
                &[stride, h.bpp()],
                |greedy, trials| {
                    if first != 0 {
                        return greedy;
                    }
                    let price = |k: usize| trials[k].bits + 0.6 * stride as f64 * scores[k];
                    (0..5)
                        .min_by(|&a, &b| price(a).total_cmp(&price(b)))
                        .unwrap_or(greedy)
                },
            );
            result.extend_from_slice(&options[winner * stride..(winner + 1) * stride]);
        }
    }
    (result != seed).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{filters::Strategy, format::Header};

    #[test]
    fn embedded_head_order_matches_training_export() {
        let v = predict([
            6.9217182926,
            11.1308140139,
            4.2090957213,
            12.8736363565,
            0.0808794137,
            0.0808794137,
            0.78515625,
            0.4686209194,
            58.5882744837,
            0.1733510993,
            0.0122584943,
            0.2045303131,
            0.0790139907,
            0.0887408394,
            0.0959360426,
            0.0338441039,
            0.0091938708,
            0.0162773652,
        ]);
        assert!((v[0] - 6.11276876).abs() < 1e-6);
        assert!((v[1] - 0.03016123).abs() < 1e-6);
    }

    #[test]
    fn statistics_reset_and_stay_finite_at_band_limits() {
        let mut stats = Scratch::new();
        let data = vec![0; 32768];
        let first = stats.features(&data);
        assert!(first[0].abs() < 1e-9);
        let ramp: Vec<_> = (0..=255).cycle().take(16384).collect();
        let features = stats.features(&ramp);
        assert!((features[0] - 8.).abs() < 1e-9);
        assert!(predict(features).iter().all(|v| v.is_finite()));
        assert_eq!(first, stats.features(&data));
        assert!(predict(first).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn alternate_requires_strict_improvement_and_exact_inflate() {
        assert!(alternate(&[0; 6143], 9000).is_none());
        let mut state = 1u32;
        let noise: Vec<u8> = (0..10000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let mut trials = 0;
        for data in [
            noise,
            vec![42; 8192],
            (0u8..=255).cycle().take(9000).collect(),
        ] {
            if let Some(stream) = alternate(&data, usize::MAX) {
                trials += 1;
                assert_eq!(inflate(&stream, data.len()).unwrap(), data);
                assert!(alternate(&data, stream.len()).is_none());
            }
        }
        assert!(trials > 0);
    }

    #[test]
    fn photographic_layout_round_trips_partial_bands_and_hidden_colors() {
        for (width, height, color) in [(1371, 257, 2), (513, 513, 6)] {
            let header = Header {
                width,
                height,
                color,
                depth: 8,
                interlaced: false,
            };
            let bytes = (0..height * width * header.channels())
                .map(|i| {
                    if color == 6 && i % 4 == 3 {
                        0
                    } else {
                        ((i / 7) ^ (i / (width * 3))) as u8
                    }
                })
                .collect();
            let mut s = Samples {
                bytes,
                passes: header.passes().unwrap().0,
                header,
            };
            let seed = s.filtered(Strategy::Fixed(0));
            assert!(!eligible(&s, s.bytes.len() / 8 - 1));
            assert!(eligible(&s, s.bytes.len() / 8));
            let stop = crate::trials::SERIAL.stop();
            let out = layout(&s, &seed, stop).unwrap();
            assert_eq!(Samples::decode(header, &out, None).unwrap().bytes, s.bytes);
            assert!(layout(&s, &seed[1..], stop).is_none());
            s.header.interlaced = true;
            assert!(!eligible(&s, seed.len()));
        }
    }
}
