#![forbid(unsafe_code)]
//! Lossless PNG/APNG optimization. Each accepted candidate must decode to every
//! original sample value, including colors beneath transparent pixels. Native-layout
//! recompression also preserves all packed scanline padding bits.

mod filters;
mod format;
mod icc;
mod large;
mod lastpng;
mod lossy;
mod maximum;
mod photo;
mod photo_features;
mod trials;
pub use lossy::optimize_lossy;
pub use trials::PngWork;
mod reduce;

use filters::{Samples, Strategy};
use format::Image;
use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::{
    TINFLStatus,
    core::{DecompressorOxide, decompress, inflate_flags::*},
};
use std::borrow::Cow;
use std::num::{NonZeroU64, NonZeroUsize};
use zenzop::Write;

/// Optional accelerator for the PNG Sub encoding of packed, non-interlaced RGBA8.
/// Input and returned bytes are contiguous RGBA without filter-prefix bytes.
/// Coordinates are in pixels. Return None to let the CPU do the work.
pub type SubFilter<'a> = dyn Fn(&[u8], usize, usize) -> Option<Vec<u8>> + 'a;

/// Row selectors receive packed RGBA8 pixels and their width and height. Return one
/// filter index (0 through 4) per row, or None to run the exact CPU MinSum search.
pub type RowSelector<'a> = dyn Fn(&[u8], usize, usize) -> Option<Vec<u8>> + 'a;

fn inflate(data: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0; size + 1];
    let (status, consumed, n) = decompress(
        &mut DecompressorOxide::new(),
        data,
        &mut out,
        0,
        TINFL_FLAG_PARSE_ZLIB_HEADER
            | TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF
            | TINFL_FLAG_COMPUTE_ADLER32,
    );
    if status != TINFLStatus::Done || consumed != data.len() || n != size {
        return Err("Invalid PNG zlib stream, checksum or scanline length".into());
    }
    out.truncate(n);
    Ok(out)
}

/// Compress arbitrary bytes into a zlib stream using the thorough Rust DEFLATE
/// search. Container writers verify their own reconstructed samples or payload.
pub fn compress_zlib_thorough(data: &[u8]) -> Result<Vec<u8>, String> {
    let baseline = zopfli_thorough(data, None)?;
    Ok(photo::alternate(data, baseline.len()).unwrap_or(baseline))
}

fn zopfli_thorough(data: &[u8], budget: Option<&trials::Workers<'_>>) -> Result<Vec<u8>, String> {
    let iterations = if data.len() <= 256 * 1024 {
        15
    } else if data.len() <= 4 * 1024 * 1024 {
        8
    } else {
        4
    };
    let mut options = zenzop::Options::default();
    options.enhanced = true;
    options.iteration_count = NonZeroU64::new(iterations).unwrap();
    options.iterations_without_improvement = NonZeroU64::new(4).unwrap();
    encode_zlib_with_budget(data, options, 1024 * 1024, budget)
}

#[cfg(test)]
fn encode_zlib(
    data: &[u8],
    options: zenzop::Options,
    block_bytes: usize,
) -> Result<Vec<u8>, String> {
    encode_zlib_with_budget(data, options, block_bytes, None)
}

fn encode_zlib_with_budget(
    data: &[u8],
    options: zenzop::Options,
    block_bytes: usize,
    workers: Option<&trials::Workers<'_>>,
) -> Result<Vec<u8>, String> {
    let mut out = vec![0x78, 0xda];
    if let Some(workers) = workers {
        // A helper borrows a slice and the preceding dictionary. It never
        // clones the full raster or the incumbent. Return each reservation
        // after joining its wave, before sampling the batch budget again.
        let mut lease = None;
        zenzop::deflate_chunks(
            options,
            data,
            NonZeroUsize::new(block_bytes).expect("nonempty search blocks"),
            &mut out,
            &workers.stop(),
            |useful| {
                drop(lease.take());
                if workers.cancelled() {
                    return 1;
                }
                lease
                    .insert(trials::Lease::new(
                        workers,
                        useful,
                        PngWork::Chunk(block_bytes),
                    ))
                    .count
            },
        )
        .map_err(|e| e.to_string())?;
    } else {
        let mut encoder = zenzop::DeflateEncoder::new(options, &mut out);
        for block in data.chunks(block_bytes) {
            encoder.write_all(block).map_err(|e| e.to_string())?;
        }
        encoder.finish().map_err(|e| e.to_string())?;
    }
    out.extend_from_slice(&adler2::adler32_slice(data).to_be_bytes());
    Ok(out)
}

fn external_sub(samples: &Samples, gpu: Option<&SubFilter<'_>>) -> Option<Vec<u8>> {
    let h = samples.header;
    if h.color != 6 || h.depth != 8 || h.interlaced {
        return None;
    }
    let accelerated = gpu?(&samples.bytes, h.width, h.height)?;
    if accelerated.len() != samples.bytes.len() {
        return None;
    }
    let mut prefixed = Vec::with_capacity(accelerated.len() + h.height);
    for row in accelerated.chunks_exact(h.width * 4) {
        prefixed.push(1);
        prefixed.extend_from_slice(row);
    }
    // A faulty accelerator can never affect the result; continue on CPU if it mismatches.
    let check = Samples::decode(h, &prefixed, None).ok()?;
    (check.bytes == samples.bytes).then_some(prefixed)
}

fn keep_if_verified(
    best: &mut Vec<u8>,
    proposed: Vec<u8>,
    expected_filtered: &[u8],
    samples: &Samples,
) {
    if proposed.len() >= best.len() {
        return;
    }
    let Ok(decoded) = inflate(&proposed, expected_filtered.len()) else {
        return;
    };
    if decoded == expected_filtered
        || Samples::decode(samples.header, &decoded, None).is_ok_and(|s| s.bytes == samples.bytes)
    {
        *best = proposed;
    }
}

// Rank regional layouts with a shared recent DEFLATE dictionary. Different
// regions can favor different filters even when no single strategy wins globally.
fn regional(layouts: &[Vec<u8>], line_bytes: usize) -> Option<Vec<u8>> {
    let size = layouts.first()?.len();
    let rows_per_block = (16 * 1024 / line_bytes).max(4);
    let block_size = line_bytes * rows_per_block;
    if size <= block_size {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    let mut probe = Vec::new();
    let mut deflate = maximum::Probe::new(3);
    for from in (0..size).step_by(block_size) {
        let to = (from + block_size).min(size);
        let history = out.len().saturating_sub(4096);
        let context = out.len() - history;
        probe.clear();
        probe.extend_from_slice(&out[history..]);
        let mut best_len = usize::MAX;
        let mut chosen = &layouts[0][from..to];
        for (i, raw) in layouts.iter().enumerate() {
            let trial = &raw[from..to];
            if layouts[..i].iter().any(|p| &p[from..to] == trial) {
                continue;
            }
            probe.truncate(context);
            probe.extend_from_slice(trial);
            let n = deflate.size(&probe, best_len);
            if n < best_len {
                chosen = trial;
                best_len = n;
            }
        }
        out.extend_from_slice(chosen);
    }
    if layouts.contains(&out) {
        return None;
    }
    Some(out)
}

struct FilterTrial {
    size: usize,
    strategy: Strategy,
    signature: u32,
    rows: Option<Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Search {
    Fast,
    Balanced,
    Thorough,
}

impl Search {
    fn from_thorough(thorough: bool) -> Self {
        if thorough { Self::Thorough } else { Self::Fast }
    }
}

struct SearchResult {
    stream: Vec<u8>,
    ranked: Vec<FilterTrial>,
}

// Restricted to zopfli_thorough, whose options are a pure function of input length.
// Never share between files or reuse for Maximum's different settings.
#[derive(Default)]
struct StreamMemo(std::sync::Mutex<Vec<MemoEntry>>);

struct MemoEntry {
    raw: Box<[u8]>,
    stream: Box<[u8]>,
}

impl StreamMemo {
    const MAX_INPUT: usize = 512 * 1024;
    const MAX_PAIRS: usize = 5;

    fn get_or_encode(
        &self,
        data: &[u8],
        encode: impl FnOnce(&[u8]) -> Result<Vec<u8>, String>,
    ) -> Result<Vec<u8>, String> {
        if data.len() > Self::MAX_INPUT {
            return encode(data);
        }
        if let Ok(cache) = self.0.lock()
            && let Some(entry) = cache.iter().find(|e| e.raw.as_ref() == data)
        {
            return Ok(entry.stream.to_vec());
        }
        // No lock across compression. Two concurrent misses are harmless.
        let result = encode(data)?;
        if result.len() <= Self::MAX_INPUT
            && let Ok(mut cache) = self.0.lock()
            && cache.len() < Self::MAX_PAIRS
            && !cache.iter().any(|e| e.raw.as_ref() == data)
        {
            cache.push(MemoEntry {
                raw: data.into(),
                stream: result.as_slice().into(),
            });
        }
        Ok(result)
    }
}

#[derive(Clone, Copy)]
struct SearchPolicy<'a> {
    level: Search,
    memo: Option<&'a StreamMemo>,
    maximum_still: bool,
}

impl From<Search> for SearchPolicy<'_> {
    fn from(level: Search) -> Self {
        Self {
            level,
            memo: None,
            maximum_still: false,
        }
    }
}

fn rank<'a>(
    strategies: &[Strategy],
    candidate: impl Fn(Strategy) -> Cow<'a, [u8]> + Sync,
    level: Search,
    filtered: &[u8],
    samples: &Samples,
    best: &mut Vec<u8>,
    workers: Option<&trials::Workers<'_>>,
) -> Vec<FilterTrial> {
    let lease = workers.map(|pool| {
        trials::Lease::new(
            pool,
            strategies.len().clamp(1, 4),
            PngWork::Filter(filtered.len()),
        )
    });
    let count = lease.as_ref().map_or(1, |l| l.count);
    let stop = workers.map(trials::Workers::stop);
    let mut ranked = Vec::new();
    let mut jobs = Vec::with_capacity(count);
    // Filter IDs determine the bytes exactly for a given set of samples.
    // Bound ID storage even for very tall, narrow inputs.
    let save_rows = samples.passes.iter().map(|p| p.rows).sum::<usize>() <= 1024 * 1024;
    for group in strategies.chunks(count) {
        if stop.is_some_and(trials::Stop::cancelled) {
            break;
        }
        let start = ranked.len();
        trials::ordered(
            group,
            |&s| (s, candidate(s)),
            |(s, trial)| {
                let rows = save_rows.then(|| samples.row_choices(&trial));
                let signature = adler2::adler32_slice(rows.as_deref().unwrap_or(trial.as_ref()));
                if ranked.iter().any(|previous: &FilterTrial| {
                    previous.signature == signature
                        && if save_rows {
                            previous.rows == rows
                        } else {
                            trial == candidate(previous.strategy)
                        }
                }) {
                    return;
                }
                let fast = matches!(
                    s,
                    Strategy::Original | Strategy::MinSum | Strategy::Fixed(0)
                );
                let high = level == Search::Thorough || (level == Search::Balanced && !fast);
                jobs.push((trial, if high { 9 } else { 6 }));
                ranked.push(FilterTrial {
                    size: 0,
                    strategy: s,
                    signature,
                    rows,
                });
            },
        );
        // Only the file thread compares results, in exactly the same order
        // as a serial search. Do not retain completed rasters across waves.
        let mut entries = ranked[start..].iter_mut();
        trials::ordered(
            &jobs,
            |(trial, effort)| maximum::rank_stream(trial, *effort, stop),
            |stream| {
                let Some(stream) = stream.filter(|_| !stop.is_some_and(trials::Stop::cancelled))
                else {
                    return;
                };
                entries.next().unwrap().size = stream.len();
                keep_if_verified(best, stream, filtered, samples);
            },
        );
        jobs.clear();
    }
    ranked
}

fn search(
    original: &[u8],
    filtered: &[u8],
    samples: &Samples,
    SearchPolicy {
        level,
        memo,
        maximum_still,
    }: SearchPolicy<'_>,
    gpu: Option<&SubFilter<'_>>,
    selector: Option<&RowSelector<'_>>,
    workers: &trials::Workers<'_>,
) -> Result<SearchResult, String> {
    let thorough = level == Search::Thorough;
    let external = external_sub(samples, gpu);
    let h = samples.header;
    let chosen = selector
        .filter(|_| h.color == 6 && h.depth == 8 && !h.interlaced)
        .and_then(|choose| choose(&samples.bytes, h.width, h.height))
        .and_then(|choices| samples.filtered_choices(&choices));
    let external_rows = chosen.is_some();
    let min_sum = chosen.unwrap_or_else(|| samples.filtered(Strategy::MinSum));
    workers.check()?;
    let mut strategies = vec![Strategy::Original, Strategy::MinSum, Strategy::Fixed(0)];
    let small_balanced = level == Search::Balanced && filtered.len() <= 4 * 1024 * 1024;
    if thorough || small_balanced {
        strategies.extend([
            Strategy::Fixed(1),
            Strategy::Fixed(2),
            Strategy::Fixed(3),
            Strategy::Fixed(4),
            Strategy::Runs,
            Strategy::Entropy,
            Strategy::PairEntropy,
            Strategy::ContextEntropy,
        ]);
        if thorough
            && filtered.len() <= 2 * 1024 * 1024
            && samples.passes.iter().map(|p| p.rows).sum::<usize>() <= 4096
        {
            strategies.push(Strategy::DeflateEstimate);
        }
    } else if level == Search::Balanced {
        // Larger frames get only three extra full-stream passes.
        strategies.extend([Strategy::Fixed(1), Strategy::Fixed(2), Strategy::Fixed(4)]);
    } else if external.is_some() {
        strategies.push(Strategy::Fixed(1));
    }
    if external.is_some() {
        for s in &mut strategies {
            if *s == Strategy::Fixed(1) {
                *s = Strategy::Accelerated;
            }
        }
    }
    let candidate = |s| -> Cow<'_, [u8]> {
        match s {
            Strategy::Original => Cow::Borrowed(filtered),
            Strategy::MinSum => Cow::Borrowed(&min_sum),
            Strategy::Accelerated => Cow::Borrowed(external.as_ref().unwrap()),
            _ => Cow::Owned(samples.filtered(s)),
        }
    };
    let mut best = original.to_vec();
    let mut ranked = rank(
        &strategies,
        candidate,
        level,
        filtered,
        samples,
        &mut best,
        (maximum_still && filtered.len() > 4 * 1024 * 1024).then_some(workers),
    );
    workers.check()?;
    // Give the leading Fast layout one higher-effort pass, retaining the
    // old stream if the second encoder fails to beat it.
    if small_balanced
        && let Some(first) = ranked.iter().min_by_key(|trial| trial.size)
        && matches!(
            first.strategy,
            Strategy::Original | Strategy::MinSum | Strategy::Fixed(0)
        )
    {
        let compressed = compress_to_vec_zlib(&candidate(first.strategy), 9);
        keep_if_verified(&mut best, compressed, filtered, samples);
    }
    if thorough {
        ranked.sort_by_key(|entry| entry.size);
        let finalists = if filtered.len() <= 2 * 1024 * 1024 {
            3
        } else if filtered.len() <= 8 * 1024 * 1024 {
            2
        } else {
            1
        };
        let mut region = None;
        if !h.interlaced && (16 * 1024..=2 * 1024 * 1024).contains(&filtered.len()) {
            let layouts: Vec<_> = ranked
                .iter()
                .take(5)
                .filter_map(|v| {
                    v.rows
                        .as_ref()
                        .and_then(|rows| samples.filtered_choices(rows))
                })
                .collect();
            if let Some(raw) = regional(&layouts, samples.passes[0].bytes + 1) {
                let compressed = compress_to_vec_zlib(&raw, 9);
                let promising = ranked
                    .get(finalists - 1)
                    .is_none_or(|v| compressed.len() <= v.size);
                keep_if_verified(&mut best, compressed, filtered, samples);
                if promising {
                    region = Some(raw);
                }
            }
        }
        let mut regular = 0;
        let mut jobs = Vec::new();
        if let Some(raw) = &region {
            jobs.push(StrategySource::Region(raw));
        }
        for (
            rank,
            FilterTrial {
                strategy: s, rows, ..
            },
        ) in ranked.iter().enumerate()
        {
            if *s == Strategy::ContextEntropy {
                if rank >= finalists {
                    continue;
                }
            } else {
                if regular == finalists {
                    continue;
                }
                regular += 1;
            }
            jobs.push(StrategySource::Ranked(*s, rows.as_deref()));
        }
        trials::run(
            &mut best,
            filtered.len(),
            workers,
            jobs.len(),
            |i, best, budget| {
                let trial = match jobs[i] {
                    StrategySource::Region(raw) => Cow::Borrowed(raw),
                    StrategySource::Ranked(
                        s @ (Strategy::Original | Strategy::MinSum | Strategy::Accelerated),
                        _,
                    ) => candidate(s),
                    StrategySource::Ranked(s, rows) => rows
                        .and_then(|v| samples.filtered_choices(v))
                        .map(Cow::Owned)
                        .unwrap_or_else(|| candidate(s)),
                };
                let chunks = budget.filter(|_| maximum_still && trial.len() > 4 * 1024 * 1024);
                let encode = |data: &[u8]| zopfli_thorough(data, chunks);
                let candidate = match memo {
                    Some(cache) => cache.get_or_encode(&trial, encode),
                    None => encode(&trial),
                };
                if let Ok(compressed) = candidate {
                    keep_if_verified(best, compressed, filtered, samples);
                }
            },
        );
    }
    if external_rows {
        // A selector can choose any valid layout, not necessarily CPU MinSum.
        ranked.retain(|entry| entry.strategy != Strategy::MinSum);
    }
    Ok(SearchResult {
        stream: best,
        ranked,
    })
}

enum StrategySource<'a> {
    Region(&'a [u8]),
    Ranked(Strategy, Option<&'a [u8]>),
}

/// Optimize a PNG or APNG and retain the original when every valid candidate is larger.
pub fn optimize(input: &[u8], thorough: bool) -> Result<Vec<u8>, String> {
    optimize_with_sub(input, thorough, None)
}

/// As `optimize`, with an optional externally computed Sub-filter candidate.
pub fn optimize_with_sub(
    input: &[u8],
    thorough: bool,
    gpu: Option<&SubFilter<'_>>,
) -> Result<Vec<u8>, String> {
    optimize_impl(
        input,
        Search::from_thorough(thorough),
        gpu,
        None,
        true,
        &trials::SERIAL,
        None,
    )
}

/// As `optimize`, using an optional accelerator for per-row MinSum filter selection.
/// The CPU applies the reported filters and verifies every final compressed frame.
pub fn optimize_with_rows(
    input: &[u8],
    thorough: bool,
    selector: Option<&RowSelector<'_>>,
) -> Result<Vec<u8>, String> {
    optimize_with_rows_and_workers(input, thorough, selector, &trials::serial)
}

/// Like [`optimize_with_rows`], with a caller-provided budget for the independent
/// DEFLATE searches. Before each parallel phase, the calling thread supplies the
/// useful worker limit (including itself) and the filtered raster size in bytes.
/// Return the granted worker count, including the caller. Zero means serial.
pub fn optimize_with_rows_and_workers(
    input: &[u8],
    thorough: bool,
    selector: Option<&RowSelector<'_>>,
    workers: &dyn Fn(usize, usize) -> usize,
) -> Result<Vec<u8>, String> {
    optimize_impl(
        input,
        Search::from_thorough(thorough),
        None,
        selector,
        true,
        &trials::Workers::new(&|n, work| workers(n, work.bytes()), None),
        None,
    )
}

/// Compare additional reversible PNG filters without running iterative
/// Zopfli searches. Accept only candidates that pass the normal checks.
pub fn optimize_balanced_with_rows(
    input: &[u8],
    selector: Option<&RowSelector<'_>>,
) -> Result<Vec<u8>, String> {
    optimize_impl(
        input,
        Search::Balanced,
        None,
        selector,
        true,
        &trials::SERIAL,
        None,
    )
}

/// Recompress native frame samples without changing the layout or the 13 IHDR
/// bytes. This keeps a containing icon's pixel-format directory entry valid.
pub fn optimize_preserving_header(input: &[u8], thorough: bool) -> Result<Vec<u8>, String> {
    let output = optimize_impl(
        input,
        Search::from_thorough(thorough),
        None,
        None,
        false,
        &trials::SERIAL,
        None,
    )?;
    // IHDR is the validated first chunk and is always exactly 13 bytes long.
    if output.get(16..29) != input.get(16..29) {
        return Ok(input.to_vec());
    }
    Ok(output)
}

/// Run the thorough optimizer first, then search additional frame layouts and
/// DEFLATE encodings. The completed thorough output is always retained as a candidate.
pub fn optimize_maximum_with_rows(
    input: &[u8],
    selector: Option<&RowSelector<'_>>,
) -> Result<Vec<u8>, String> {
    optimize_maximum_with_rows_and_workers(input, selector, &trials::serial)
}

/// Like [`optimize_maximum_with_rows`], with the worker budget described in
/// [`optimize_with_rows_and_workers`]. The order of ties is independent of it.
/// For a phase that only prepares chunks, the size is the upper bound on
/// one chunk, not the size of the full image. Phases do not overlap.
pub fn optimize_maximum_with_rows_and_workers(
    input: &[u8],
    selector: Option<&RowSelector<'_>>,
    workers: &dyn Fn(usize, usize) -> usize,
) -> Result<Vec<u8>, String> {
    optimize_maximum_with_budget(input, selector, &|n, work| workers(n, work.bytes()), None)
}

/// Run Maximum with a shared budget for file and image-level work.
/// The callback runs on the file thread only. It receives a worker limit
/// including that thread and a description of one task. Return a count
/// including the caller. A request for one worker releases any helpers.
/// Helpers are always joined before the next request. The optional stop
/// flag must stay set once requested. Cancellation returns an error and
/// never hands an unfinished candidate back to the caller.
pub fn optimize_maximum_with_budget(
    input: &[u8],
    selector: Option<&RowSelector<'_>>,
    grant: &dyn Fn(usize, PngWork) -> usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>, String> {
    let workers = &trials::Workers::new(grant, cancel);
    workers.check()?;
    if let Some((image, stride)) = Image::large_still(input)? {
        let result = large::repack(input, &image, stride, workers)?;
        workers.check()?;
        return Ok(result);
    }
    let mut previous = Vec::new();
    let best = optimize_impl(
        input,
        Search::Thorough,
        None,
        selector,
        true,
        workers,
        Some(&mut previous),
    )?;
    workers.check()?;
    // The baseline has already been fully validated; an optional search that
    // cannot validate its result must never turn that success into an error.
    let best = maximum::improve(&best, workers, &previous)
        .ok()
        .flatten()
        .filter(|v| v.len() < best.len())
        .unwrap_or(best);
    // Keep the original samples available even if an earlier trial chose
    // another depth or palette. Never discard a verified winner on a tie.
    drop(previous);
    workers.check()?;
    let result = lastpng::improve(input, &best)
        .filter(|candidate| candidate.len() < best.len())
        .unwrap_or(best);
    workers.check()?;
    Ok(result)
}

fn optimize_impl(
    input: &[u8],
    level: Search,
    gpu: Option<&SubFilter<'_>>,
    selector: Option<&RowSelector<'_>>,
    allow_layout_reduction: bool,
    workers: &trials::Workers<'_>,
    mut maximum_trials: Option<&mut Vec<FilterTrial>>,
) -> Result<Vec<u8>, String> {
    let image = Image::parse(input)?;
    if image.preserve_entire_file {
        for stream in &image.streams {
            let filtered = inflate(&image.compressed(stream), stream.header.passes()?.1)?;
            Samples::decode(stream.header, &filtered, image.palette)?;
        }
        return Ok(input.to_vec());
    }
    let mut streams: Vec<Vec<u8>> = Vec::with_capacity(image.streams.len());
    let mut recent = std::collections::VecDeque::<(u32, usize)>::new();
    let mut reduced = None;
    for (index, stream) in image.streams.iter().enumerate() {
        workers.check()?;
        let original = image.compressed(stream);
        if let Some(id) = image.repeat_frame(index, &original, &mut recent) {
            streams.push(streams[id].clone());
            continue;
        }
        let raw = inflate(&original, stream.header.passes()?.1)?;
        let samples = Samples::decode(stream.header, &raw, image.palette)?;
        // An 8-bit gray ramp and its indexed representation can use identical bytes.
        // Payload bound is 5 MiB. Drop all state before moving to the next image.
        let memo = (allow_layout_reduction
            && level == Search::Thorough
            && image.streams.len() == 1
            && !image.header.interlaced
            && image.header.color == 0
            && image.header.depth == 8
            && raw.len() <= StreamMemo::MAX_INPUT)
            .then(StreamMemo::default);
        let policy = SearchPolicy {
            level,
            memo: memo.as_ref(),
            maximum_still: maximum_trials.is_some() && image.is_still(),
        };
        let SearchResult {
            stream: best,
            ranked,
        } = search(&original, &raw, &samples, policy, gpu, selector, workers)?;
        workers.check()?;
        if image.streams.len() == 1
            && let Some(cache) = maximum_trials.as_deref_mut()
        {
            *cache = ranked;
        }
        if allow_layout_reduction && image.streams.len() == 1 {
            // Failure to validate an optional layout only disqualifies that candidate.
            // Input validation happened above, and native candidates remain available.
            reduced = reduce::candidate(&image, &samples, policy, workers)
                .ok()
                .flatten();
        }
        streams.push(best);
    }
    let mut output = image.rebuild(&streams, input.len());
    if let Some(candidate) = reduced.filter(|c| c.len() < output.len()) {
        // The layout can change even when IHDR is identical (palette reorder).
        if let Some(cache) = maximum_trials {
            cache.clear();
        }
        output = candidate;
    }
    Ok(if output.len() < input.len() {
        output
    } else {
        input.to_vec()
    })
}

#[cfg(test)]
mod tests;
