//! Use the temporary example layout documented in bench/performance.fr.md.
#![allow(dead_code)]
#[path = "reference/cpu.rs"]
mod cpu;
#[path = "../src/metal.rs"]
mod new;
#[path = "reference/metal.rs"]
mod old;

fn main() {
    println!("width,height,bytes,original_ns,optimized_ns,optimized_faster_pairs,n");
    for (w, h) in [
        (1024, 512),
        (1024, 1024),
        (64, 8192),
        (8192, 64),
        (8, 16384),
        (16384, 8),
        (2048, 1024),
        (3840, 2160),
        (4096, 2160),
        (2048, 2048),
        (3072, 2048),
        (1024, 8192),
        (8192, 1024),
    ] {
        let mut state = 9911_u32;
        let data: Vec<u8> = (0..w * h * 4)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let expected = cpu::rows(&data, w);
        let mut times = [Vec::new(), Vec::new()];
        let mut wins = 0;
        // Four warm-up pairs, alternating which shader goes first.
        for i in 0..44 {
            let mut pair = [0; 2];
            for j in 0..2 {
                let idx = (i + j) % 2;
                let start = std::time::Instant::now();
                let result = if idx == 0 {
                    old::choose(&data, w, h)
                } else {
                    new::choose(&data, w, h)
                }
                .unwrap();
                let elapsed = start.elapsed().as_nanos();
                assert!(expected == result, "{idx} {w} {h} outputs differ");
                pair[idx] = elapsed;
                if i >= 4 {
                    times[idx].push(elapsed);
                }
            }
            if i >= 4 && pair[1] < pair[0] {
                wins += 1;
            }
        }
        let [a, b] = times.map(|mut xs| {
            xs.sort();
            (xs[19] + xs[20]) / 2
        });
        println!("{w},{h},{},{a},{b},{wins},40", data.len());
    }
}
