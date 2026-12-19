#![forbid(unsafe_code)]
macro_rules! coder {
    ($f:ident,$z:ident) => {
        fn $f(
            bytes: &[u8],
            enhanced: bool,
            rounds: u64,
            patience: u64,
            splits: u16,
            block: usize,
        ) -> Vec<u8> {
            use $z::Write;
            let mut op = $z::Options::default();
            op.enhanced = enhanced;
            op.iteration_count = rounds.try_into().unwrap();
            op.iterations_without_improvement = patience.try_into().unwrap();
            op.maximum_block_splits = splits;
            let mut out = Vec::new();
            let mut e = $z::DeflateEncoder::new(op, &mut out);
            for chunk in bytes.chunks(block) {
                e.write_all(chunk).unwrap();
            }
            e.finish().unwrap();
            out
        }
    };
}
coder!(before, old);
coder!(after, new);
fn main() {
    let mut n = 0;
    let mut totals = [0u128; 2];
    for size in [1, 2, 3, 11, 190, 258, 513, 1280, 3329, 8193, 32912] {
        for kind in 0..6 {
            let mut r = 0x1bb5ac79u32;
            let data: Vec<u8> = (0..size)
                .map(|i| {
                    r ^= r << 13;
                    r ^= r >> 17;
                    r ^= r << 5;
                    match kind {
                        0 => 0,
                        1 => (i % 7) as u8,
                        2 => r as u8,
                        3 => (r % 4) as u8,
                        4 => {
                            if i % 1130 < 1070 {
                                5
                            } else {
                                r as u8
                            }
                        }
                        _ => (i * i % 241) as u8,
                    }
                })
                .collect();
            for (enhanced, rounds, patience, splits, block) in [
                (true, 15, 4, 15, 1048576),
                (false, 48, 10, 32, 262144),
                (true, 48, 10, 40, 1048576),
                (true, 31, 32, 4, 4096),
            ] {
                let mut results = [Vec::new(), Vec::new()];
                for k in [n % 2, 1 - n % 2] {
                    let now = std::time::Instant::now();
                    results[k] =
                        [before, after][k](&data, enhanced, rounds, patience, splits, block);
                    totals[k] += now.elapsed().as_micros();
                }
                assert!(results[0] == results[1], "case {n} size={size} type={kind}");
                assert!(miniz_oxide::inflate::decompress_to_vec(&results[1]).unwrap() == data);
                n += 1;
            }
        }
    }
    println!(
        "{n} byte-identical raw DEFLATE streams, {n} round trips OK, cumulative microseconds {totals:?}"
    );
}
