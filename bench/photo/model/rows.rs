#![forbid(unsafe_code)]
//! Replay the same reversible PNG rows with three local scoring rules.
use lastpng_deflate::internals::BandProbe;
use std::io::{self, Read};
use zenzop::Write;

fn price(planes: &[Vec<u8>], stride: usize, scores: &[f64]) -> usize {
    let mut probe = BandProbe::new();
    let mut history = Vec::new();
    let mut result = Vec::with_capacity(planes[0].len());
    let mut options = vec![0; 5 * stride];
    for start in (0..planes[0].len()).step_by(stride) {
        for (k, dest) in options.chunks_exact_mut(stride).enumerate() {
            dest.copy_from_slice(&planes[k][start..start + stride]);
            assert_eq!(dest[0], k as u8);
        }
        probe.trim_history(&mut history);
        let (winner, _) =
            probe.select(&mut history, &options, stride, &[stride, 3], |_, trials| {
                let cost =
                    |k: usize| trials[k].bits + 0.6 * stride as f64 * scores[k].clamp(0., 8.);
                (0..5).min_by(|&a, &b| cost(a).total_cmp(&cost(b))).unwrap()
            });
        result.extend_from_slice(&options[winner * stride..(winner + 1) * stride]);
    }
    let mut opts = zenzop::Options::default();
    opts.enhanced = true;
    opts.iteration_count = 4.try_into().unwrap();
    opts.iterations_without_improvement = 3.try_into().unwrap();
    let mut z = zenzop::DeflateEncoder::new(opts, Vec::new());
    z.write_all(&result).unwrap();
    let bytes = z.finish().unwrap().into_inner();
    assert_eq!(
        miniz_oxide::inflate::decompress_to_vec(&bytes).unwrap(),
        result
    );
    bytes.len() + 6
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    println!("strip,probe,miniz,network");
    for i in 0..400 {
        let mut scores = [0.; 10];
        for v in &mut scores {
            let mut word = [0; 8];
            input.read_exact(&mut word)?;
            *v = f64::from_le_bytes(word);
            assert!(v.is_finite());
        }
        let mut data = Vec::new();
        for _ in 0..9 {
            let mut word = [0; 4];
            input.read_exact(&mut word)?;
            let n = u32::from_le_bytes(word) as usize;
            assert!((3..=32768).contains(&n));
            let mut d = vec![0; n];
            input.read_exact(&mut d)?;
            data.push(d);
        }
        let rows = data[0].len() - data[6].len();
        let stride = data[0].len() / rows;
        assert_eq!(stride * rows, data[0].len());
        assert_eq!((stride - 1) % 3, 0);
        let cost = |s: &[f64]| price(&data, stride, s);
        println!(
            "{i},{},{},{}",
            cost(&[0.; 5]),
            cost(&scores[..5]),
            cost(&scores[5..])
        );
    }
    assert_eq!(input.read(&mut [0])?, 0);
    Ok(())
}
