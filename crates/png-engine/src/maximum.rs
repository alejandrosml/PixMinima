//! Additional lossless searches for the opt-in maximum setting.
use super::{
    encode_zlib_with_budget,
    filters::{Samples, Strategy},
    format::Image,
    inflate, keep_if_verified, photo, regional, trials,
};
use miniz_oxide::deflate::{
    compress_to_vec, compress_to_vec_zlib,
    core::{
        CompressionStrategy, CompressorOxide, TDEFLFlush, TDEFLStatus, compress_to_output,
        create_comp_flags_from_zip_params,
    },
};
use std::{collections::VecDeque, num::NonZeroU64};

struct Layout {
    size: usize,
    rows: Vec<u8>,
}

fn record(
    layouts: &mut Vec<Layout>,
    best: &mut Vec<u8>,
    data: &[u8],
    seed: &[u8],
    samples: &Samples,
    stop: trials::Stop<'_>,
) {
    if stop.cancelled() {
        return;
    }
    let rows = samples.row_choices(data);
    if layouts.iter().any(|l| l.rows == rows) {
        return;
    }
    let Some(compressed) = rank_stream(data, 9, Some(stop)) else {
        return;
    };
    layouts.push(Layout {
        size: compressed.len(),
        rows,
    });
    // Reconstruct the raster, rather than trusting that a selector produced a
    // valid filter layout for these channels and the active Adam7 subdivision.
    keep_if_verified(best, compressed, seed, samples);
}

// Keep exactly one input slice and one Finish call. Let miniz hand us each
// output block so a pending cancellation can discard the stream promptly.
fn deflate_checked(
    data: &[u8],
    level: u8,
    strategy: CompressionStrategy,
    stop: trials::Stop<'_>,
) -> Option<Vec<u8>> {
    if stop.cancelled() {
        return None;
    }
    let flags = create_comp_flags_from_zip_params(i32::from(level), 1, strategy as i32);
    let mut encoder = CompressorOxide::new(flags);
    let mut output = Vec::new();
    let (status, n) = compress_to_output(&mut encoder, data, TDEFLFlush::Finish, |part| {
        if stop.cancelled() {
            return false;
        }
        output.extend_from_slice(part);
        true
    });
    (status == TDEFLStatus::Done && n == data.len()).then_some(output)
}

pub(super) fn rank_stream(
    data: &[u8],
    level: u8,
    stop: Option<trials::Stop<'_>>,
) -> Option<Vec<u8>> {
    if let Some(stop) = stop {
        if let Some(result) = deflate_checked(data, level, CompressionStrategy::Default, stop) {
            return Some(result);
        }
        if stop.cancelled() {
            return None;
        }
    }
    Some(compress_to_vec_zlib(data, level))
}

// Row and band probes only need a length. Reuse miniz's allocations, reset
// the complete dictionary between probes, and stop emitting as soon as the
// stream cannot strictly improve the incumbent. No actual output is pruned.
pub(super) struct Probe {
    encoder: CompressorOxide,
    level: u8,
}

impl Probe {
    pub(super) fn new(level: u8) -> Self {
        let flags = create_comp_flags_from_zip_params(i32::from(level), 0, 0);
        Self {
            encoder: CompressorOxide::new(flags),
            level,
        }
    }

    pub(super) fn size(&mut self, data: &[u8], limit: usize) -> usize {
        self.encoder.reset();
        let mut size = 0;
        let (status, n) = compress_to_output(&mut self.encoder, data, TDEFLFlush::Finish, |part| {
            size += part.len();
            size < limit
        });
        if size >= limit {
            limit
        } else if status == TDEFLStatus::Done && n == data.len() {
            size
        } else {
            compress_to_vec(data, self.level).len().min(limit)
        }
    }
}

// Each branch starts from exactly the same LZ77 dictionary and pending
// Huffman block. Finishing the clone prices each row in the actual stream.
// Keep the winning row without flushing the encoder used for the next branch.
fn incremental(
    fixed: &[Vec<u8>],
    stride: usize,
    level: i32,
    strategy: CompressionStrategy,
) -> Option<Vec<u8>> {
    let size = fixed[0].len();
    let mut encoder =
        CompressorOxide::new(create_comp_flags_from_zip_params(level, 0, strategy as i32));
    let mut out = Vec::with_capacity(size);
    for start in (0..size).step_by(stride) {
        let mut best = usize::MAX;
        let mut chosen = 0;
        for (f, layout) in fixed.iter().enumerate() {
            let row = &layout[start..start + stride];
            let mut branch = encoder.clone();
            let mut bytes = 0;
            let (status, n) = compress_to_output(&mut branch, row, TDEFLFlush::Finish, |part| {
                bytes += part.len();
                true
            });
            if status != TDEFLStatus::Done || n != stride {
                return None;
            }
            if bytes < best {
                best = bytes;
                chosen = f;
            }
        }
        let row = &fixed[chosen][start..start + stride];
        let (status, n) = compress_to_output(&mut encoder, row, TDEFLFlush::None, |_| true);
        if status != TDEFLStatus::Okay || n != stride {
            return None;
        }
        out.extend_from_slice(row);
    }
    Some(out)
}

// Each trial changes one complete row. Its dictionary context and the following
// rows stay fixed so the score includes matches that *start on later rows*.
// Scanning in alternating directions exposes dependencies on both neighbors.
fn coordinate_sweep(seed: &[u8], fixed: &[Vec<u8>], stride: usize, reverse: bool) -> Vec<u8> {
    let mut out = seed.to_vec();
    let count = out.len() / stride;
    let neighbors = (8192 / stride).clamp(1, 4);
    let mut probe = Vec::new();
    let mut deflate = Probe::new(3);
    for step in 0..count {
        let row = if reverse { count - 1 - step } else { step };
        let start = row.saturating_sub(neighbors) * stride;
        let end = ((row + neighbors + 1).min(count)) * stride;
        let index = row * stride;
        let local = index - start;
        probe.clear();
        probe.extend_from_slice(&out[start..end]);
        let initial = out[index] as usize;
        let mut id = initial;
        let mut size = deflate.size(&probe, usize::MAX);
        for (f, layout) in fixed.iter().enumerate() {
            if f == initial {
                continue;
            }
            probe[local..local + stride].copy_from_slice(&layout[index..index + stride]);
            let n = deflate.size(&probe, size);
            if n < size {
                id = f;
                size = n;
            }
        }
        out[index..index + stride].copy_from_slice(&fixed[id][index..index + stride]);
    }
    out
}

// For one Laplace-smoothed global symbol distribution, choose the cheapest
// filter per row under that distribution. Re-estimating the distribution from
// the new layout adapts Huffman costs without fabricating any pixel values.
fn global_huffman(seed: &[u8], fixed: &[Vec<u8>], stride: usize) -> Vec<u8> {
    let mut frequencies = [1u32; 256];
    for &b in seed {
        frequencies[b as usize] += 1;
    }
    let total = (seed.len() + 256) as f64;
    let cost = frequencies.map(|v| ((total / f64::from(v)).log2() * 1024.0).round() as u32);
    let mut out = Vec::with_capacity(seed.len());
    for start in (0..seed.len()).step_by(stride) {
        let best = fixed
            .iter()
            .map(|data| &data[start..start + stride])
            .min_by_key(|row| {
                row.iter()
                    .map(|&v| u64::from(cost[v as usize]))
                    .sum::<u64>()
            })
            .unwrap();
        out.extend_from_slice(best);
    }
    out
}

// Coordinate descent over successively shorter bands. Score the entire stream
// to include cross-band LZ77 matches and shared Huffman blocks.
fn band_search(leaders: &[Vec<u8>], stride: usize) -> Option<Vec<u8>> {
    let mut best = leaders.first()?.clone();
    let rows = best.len() / stride;
    if rows < 16 || leaders.len() < 2 {
        return None;
    }
    let mut deflate = Probe::new(7);
    let mut size = deflate.size(&best, usize::MAX);
    let mut saved = Vec::new();
    for division in [4, 8] {
        let band = rows.div_ceil(division) * stride;
        for start in (0..best.len()).step_by(band) {
            let end = (start + band).min(best.len());
            saved.clear();
            saved.extend_from_slice(&best[start..end]);
            let mut winner = None;
            for (idx, layout) in leaders.iter().enumerate() {
                let part = &layout[start..end];
                if part == saved || leaders[..idx].iter().any(|p| &p[start..end] == part) {
                    continue;
                }
                best[start..end].copy_from_slice(part);
                let trial = deflate.size(&best, size);
                if trial < size {
                    size = trial;
                    winner = Some(idx);
                }
            }
            match winner {
                Some(idx) => best[start..end].copy_from_slice(&leaders[idx][start..end]),
                None => best[start..end].copy_from_slice(&saved),
            }
        }
    }
    (!leaders.contains(&best)).then_some(best)
}

fn options(iterations: u64, patience: u64, splits: u16, enhanced: bool) -> zenzop::Options {
    let mut options = zenzop::Options::default();
    options.iteration_count = NonZeroU64::new(iterations).unwrap();
    options.iterations_without_improvement = NonZeroU64::new(patience).unwrap();
    options.maximum_block_splits = splits;
    options.enhanced = enhanced;
    options
}

fn frame(
    original: &[u8],
    seed: &[u8],
    samples: &Samples,
    workers: &trials::Workers<'_>,
    previous: &[super::FilterTrial],
    still: bool,
) -> Vec<u8> {
    let mut best = original.to_vec();
    let bytes = seed.len();
    let iterations = if bytes <= 256 * 1024 {
        48
    } else if bytes <= 4 * 1024 * 1024 {
        30
    } else {
        14
    };
    // Both parsers use dynamic blocks. Preserve the original boundaries and
    // split limits even when a file can use more than one core.
    let enhanced = (options(iterations, 10, 40, true), 1024 * 1024);
    let classic = (options(iterations, 10, 32, false), 256 * 1024);
    let stop = workers.stop();
    let encode = |data: &[u8], (plan, size), budget: Option<&trials::Workers<'_>>| {
        let chunks = budget.filter(|_| still && bytes > 4 * 1024 * 1024);
        encode_zlib_with_budget(data, plan, size, chunks)
    };
    // The verified Thorough stream is the incumbent. On medium rasters a
    // level-8 lookahead with the classic parser can beat the neural proposal.
    // Avoid allocating its five full rasters beyond the old 4 MiB limit.
    if still
        && photo::eligible(samples, original.len())
        && let Some(data) = std::panic::catch_unwind(|| photo::layout(samples, seed, stop))
            .ok()
            .flatten()
    {
        let medium =
            bytes > 2 * 1024 * 1024 && bytes <= 4 * 1024 * 1024 && samples.header.height <= 4096;
        trials::run(
            &mut best,
            bytes,
            workers,
            if medium { 2 } else { 1 },
            |i, best, budget| {
                if i == 0 {
                    if let Ok(stream) = encode(&data, enhanced, budget) {
                        keep_if_verified(best, stream, seed, samples);
                    }
                    if let Some(stream) = deflate_checked(&data, 9, CompressionStrategy::RLE, stop)
                    {
                        keep_if_verified(best, stream, seed, samples);
                    }
                } else {
                    let fixed: Vec<_> = (0..=4)
                        .map(|f| samples.filtered(Strategy::Fixed(f)))
                        .collect();
                    let stride = samples.passes[0].bytes + 1;
                    if let Some(raw) = incremental(&fixed, stride, 8, CompressionStrategy::Default)
                        && let Ok(stream) = encode(&raw, classic, budget)
                    {
                        keep_if_verified(best, stream, seed, samples);
                    }
                }
            },
        );
        if bytes > 2 * 1024 * 1024 {
            if workers.cancelled() {
                return best;
            }
            // Reserve a second full parse of the seed for an unsuccessful
            // search. A verified improvement lets large images stop early.
            if best.len() == original.len()
                && let Ok(stream) = encode(seed, enhanced, Some(workers))
            {
                keep_if_verified(&mut best, stream, seed, samples);
            }
            if let Some(stream) = deflate_checked(seed, 9, CompressionStrategy::RLE, stop) {
                keep_if_verified(&mut best, stream, seed, samples);
            }
            return best;
        }
    }
    if stop.cancelled() {
        return best;
    }
    let row_count = samples.passes.iter().map(|p| p.rows).sum::<usize>();
    // Store rows, not full images, for each prospective layout. Tall narrow
    // images still receive the enhanced encoding of their prior winning layout.
    if row_count > 512 * 1024 {
        if let Ok(stream) = encode(seed, enhanced, Some(workers)) {
            keep_if_verified(&mut best, stream, seed, samples);
        }
        return best;
    }
    let mut layouts = Vec::new();
    record(&mut layouts, &mut best, seed, seed, samples, stop);
    for s in [
        Strategy::Fixed(0),
        Strategy::Fixed(1),
        Strategy::Fixed(2),
        Strategy::Fixed(3),
        Strategy::Fixed(4),
        Strategy::MinSum,
        Strategy::Runs,
        Strategy::Entropy,
        Strategy::PairEntropy,
        Strategy::ContextEntropy,
    ]
    .into_iter()
    .chain((bytes <= 2 * 1024 * 1024 && row_count <= 4096).then_some(Strategy::DeflateEstimate))
    {
        if stop.cancelled() {
            return best;
        }
        // Only a native, single-frame baseline can carry over this ranking.
        // Its level-9 trial was already considered and could not improve it.
        if let Some(trial) = previous
            .iter()
            .find(|p| p.strategy == s && p.size >= original.len())
            && let Some(rows) = &trial.rows
        {
            if !layouts.iter().any(|l| l.rows == *rows) {
                layouts.push(Layout {
                    size: trial.size,
                    rows: rows.clone(),
                });
            }
        } else {
            record(
                &mut layouts,
                &mut best,
                &samples.filtered(s),
                seed,
                samples,
                stop,
            );
        }
    }
    let mut band_rows = None;
    if !samples.header.interlaced && bytes <= 4 * 1024 * 1024 && row_count <= 4096 {
        let stride = samples.passes[0].bytes + 1;
        let fixed: Vec<_> = (0..=4)
            .map(|f| samples.filtered(Strategy::Fixed(f)))
            .collect();
        for (level, mode) in [
            (3, CompressionStrategy::Filtered),
            (8, CompressionStrategy::Default),
        ] {
            if let Some(data) = incremental(&fixed, stride, level, mode) {
                record(&mut layouts, &mut best, &data, seed, samples, stop);
            }
        }
        let entropy = global_huffman(seed, &fixed, stride);
        record(&mut layouts, &mut best, &entropy, seed, samples, stop);
        let entropy2 = global_huffman(&entropy, &fixed, stride);
        record(&mut layouts, &mut best, &entropy2, seed, samples, stop);
        let forward = coordinate_sweep(seed, &fixed, stride, false);
        record(&mut layouts, &mut best, &forward, seed, samples, stop);
        let backward = coordinate_sweep(&forward, &fixed, stride, true);
        record(&mut layouts, &mut best, &backward, seed, samples, stop);
        layouts.sort_by_key(|l| l.size);
        let leaders: Vec<_> = layouts
            .iter()
            .take(6)
            .filter_map(|l| samples.filtered_choices(&l.rows))
            .collect();
        if (32 * 1024..=2 * 1024 * 1024).contains(&bytes)
            && let Some(mixed) = band_search(&leaders, stride)
        {
            // Keep this independently generated candidate outside the ranking so
            // that it cannot displace a well-compressing individual filter layout.
            band_rows = Some(samples.row_choices(&mixed));
        }
        if let Some(mixed) = regional(&leaders, stride) {
            record(&mut layouts, &mut best, &mixed, seed, samples, stop);
        }
    }
    layouts.sort_by_key(|l| l.size);
    let finalists = if bytes <= 256 * 1024 {
        8
    } else if bytes <= 4 * 1024 * 1024 {
        6
    } else {
        3
    };
    let baseline_rows = samples.row_choices(seed);
    let top: Vec<_> = layouts.iter().take(finalists).map(|l| &l.rows).collect();
    let band = band_rows.as_ref().filter(|rows| !top.contains(rows));
    enum Job<'a> {
        Seed,
        Enhanced(&'a [u8]),
        Classic(&'a [u8]),
        RleOnly(&'a [u8]),
    }
    // The seed's enhanced encoding does not influence filter ranking. Run
    // it alongside the finalists but give it priority over the verified
    // miniz stream, as it had when the seed ran before the layout search.
    let miniz = best;
    let mut best = original.to_vec();
    let mut jobs = vec![Job::Seed];
    for (rank, rows) in top.into_iter().chain(band).enumerate() {
        jobs.push(Job::Enhanced(rows));
        if rank < 2 || Some(rows) == band {
            jobs.push(Job::Classic(rows));
        }
    }
    // Default miniz sizes are a poor proxy for RLE-mode sizes on some
    // photographs. Retry that inexpensive mode on omitted row plans, without
    // spending another Zopfli budget. Preserve incumbent precedence on ties.
    if bytes <= 4 * 1024 * 1024 && row_count <= 4096 {
        for layout in layouts.iter().skip(finalists) {
            if Some(&layout.rows) != band {
                jobs.push(Job::RleOnly(&layout.rows));
            }
        }
    }
    trials::run(&mut best, bytes, workers, jobs.len(), |i, best, budget| {
        let rows = match jobs[i] {
            Job::Seed => {
                if let Ok(stream) = encode(seed, enhanced, budget) {
                    keep_if_verified(best, stream, seed, samples);
                }
                if miniz.len() < best.len() {
                    best.clone_from(&miniz);
                }
                return;
            }
            Job::Enhanced(rows) | Job::Classic(rows) | Job::RleOnly(rows) => rows,
        };
        let Some(data) = samples.filtered_choices(rows) else {
            return;
        };
        if matches!(jobs[i], Job::RleOnly(_)) {
            if let Some(stream) = deflate_checked(&data, 9, CompressionStrategy::RLE, stop) {
                keep_if_verified(best, stream, seed, samples);
            }
            return;
        }
        if matches!(jobs[i], Job::Classic(_)) {
            // The upstream and enhanced parsers take different LZ77/Huffman
            // paths. Smaller chunk boundaries also change the partition search.
            if let Ok(stream) = encode(&data, classic, budget) {
                keep_if_verified(best, stream, seed, samples);
            }
            return;
        }
        for mode in [
            CompressionStrategy::Filtered,
            CompressionStrategy::RLE,
            CompressionStrategy::HuffmanOnly,
        ] {
            if let Some(stream) = deflate_checked(&data, 9, mode, stop) {
                keep_if_verified(best, stream, seed, samples);
            }
        }
        if rows != baseline_rows
            && let Ok(stream) = encode(&data, enhanced, budget)
        {
            keep_if_verified(best, stream, seed, samples);
        }
    });
    best
}

pub(super) fn improve(
    input: &[u8],
    workers: &trials::Workers<'_>,
    previous: &[super::FilterTrial],
) -> Result<Option<Vec<u8>>, String> {
    let image = Image::parse(input)?;
    if image.preserve_entire_file {
        return Ok(None);
    }
    let mut streams: Vec<Vec<u8>> = Vec::with_capacity(image.streams.len());
    let mut recent = VecDeque::<(u32, usize)>::new();
    let still = image.is_still();
    for (i, s) in image.streams.iter().enumerate() {
        workers.check()?;
        let original = image.compressed(s);
        if let Some(id) = image.repeat_frame(i, &original, &mut recent) {
            streams.push(streams[id].clone());
            continue;
        }
        let raw = inflate(&original, s.header.passes()?.1)?;
        let samples = Samples::decode(s.header, &raw, image.palette)?;
        streams.push(frame(&original, &raw, &samples, workers, previous, still));
    }
    workers.check()?;
    let icc = super::icc::candidate(&image);
    let candidate = image.rebuild_with_profile(&streams, input.len(), icc.as_deref());
    Ok((candidate.len() < input.len()).then_some(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{MAGIC, write_chunk};

    #[test]
    fn reset_probes_match_full_deflate_even_after_a_cutoff() {
        let mut state = 0x1234_5678u32;
        let noise: Vec<_> = (0..140_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        for level in [3, 7] {
            let mut probe = Probe::new(level);
            for data in [
                &noise[..],
                &[0; 257],
                &noise[..31],
                &noise[..32_769],
                &[4; 8192],
            ] {
                let expected = compress_to_vec(data, level).len();
                for limit in [1, expected, expected + 1, usize::MAX] {
                    assert_eq!(probe.size(data, limit), expected.min(limit));
                }
            }
        }
    }

    #[test]
    fn parallel_cached_maximum_matches_uncached_serial_search() {
        // Keep a native layout with sBIT. A valid but non-MinSum selector
        // exercises the distinction between external and CPU row choices.
        let mut png = MAGIC.to_vec();
        let mut header = vec![0, 0, 1, 0, 0, 0, 0, 16];
        header.extend([8, 6, 0, 0, 0]);
        write_chunk(&mut png, b"IHDR", &[], &header);
        write_chunk(&mut png, b"sBIT", &[], &[8; 4]);
        let mut raw = Vec::new();
        for y in 0..16 {
            raw.push(0);
            for x in 0..256 {
                raw.extend([(x / 8) as u8, y, (x % 3) as u8, 0]);
            }
        }
        write_chunk(&mut png, b"IDAT", &[], &compress_to_vec_zlib(&raw, 0));
        write_chunk(&mut png, b"IEND", &[], &[]);
        let selector: &crate::RowSelector<'_> = &|_, _, rows| Some(vec![3; rows]);
        let serial = crate::optimize_with_rows(&png, true, Some(selector)).unwrap();
        let expected = improve(&serial, &trials::SERIAL, &[])
            .unwrap()
            .unwrap_or(serial);
        let mut calls = Vec::new();
        let requests = std::cell::RefCell::new(&mut calls);
        let result =
            crate::optimize_maximum_with_rows_and_workers(&png, Some(selector), &|n, bytes| {
                assert_eq!(bytes, raw.len());
                requests.borrow_mut().push(n);
                n.min(3)
            })
            .unwrap();
        assert_eq!(result, expected);
        assert!(calls.iter().filter(|&&n| n > 1).count() >= 2);
        assert_eq!(calls.last(), Some(&1));
    }
}
