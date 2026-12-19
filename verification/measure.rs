//! CPU-only comparison of two pixminima-compute revisions. See README.md.
//! The timed section excludes image generation, verification and PNG encoding.
use std::hint::black_box;
use std::time::{Duration, Instant};

const SERIES: usize = 15;
const REPEATS: u32 = 5;

type Selector = fn(&[u8], usize, usize) -> Vec<u8>;

fn baseline(bytes: &[u8], width: usize, height: usize) -> Vec<u8> {
    before::choose_rows(bytes, width, height, before::ComputeMode::Cpu).unwrap()
}

fn candidate(bytes: &[u8], width: usize, height: usize) -> Vec<u8> {
    after::choose_rows(bytes, width, height, after::ComputeMode::Cpu).unwrap()
}

fn measure(f: Selector, bytes: &[u8], width: usize, height: usize) -> Duration {
    let start = Instant::now();
    for _ in 0..REPEATS {
        black_box(f(black_box(bytes), black_box(width), black_box(height)));
    }
    start.elapsed() / REPEATS
}

fn main() {
    let mut state = 123_u32;
    let data: Vec<u8> = (0..4 * 2048 * 1024)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        })
        .collect();

    for width in [
        1, 2, 3, 7, 9, 16, 31, 43, 173, 256, 512, 1024, 32768, 2048, 92,
    ] {
        let height = data.len() / (width * 4);
        let image = &data[..height * width * 4];
        assert!(
            baseline(image, width, height) == candidate(image, width, height),
            "different row filters at {width} x {height}"
        );
    }

    for width in [2048, 92] {
        let height = data.len() / (width * 4);
        let image = &data[..height * width * 4];
        let mut old = [Duration::ZERO; SERIES];
        let mut new = [Duration::ZERO; SERIES];
        for i in 0..SERIES {
            if i % 2 == 0 {
                old[i] = measure(baseline, image, width, height);
                new[i] = measure(candidate, image, width, height);
            } else {
                new[i] = measure(candidate, image, width, height);
                old[i] = measure(baseline, image, width, height);
            }
        }
        old.sort_unstable();
        new.sort_unstable();
        println!(
            "{width} x {height}, median per image, baseline {:.3} ms, candidate {:.3} ms",
            old[SERIES / 2].as_secs_f64() * 1000.0,
            new[SERIES / 2].as_secs_f64() * 1000.0
        );
    }
}
