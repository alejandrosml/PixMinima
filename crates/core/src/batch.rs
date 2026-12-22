//! Schedule mixed-size jobs using a snapshot of available physical memory.
//! Reserve half of the available bytes, up to 12 GiB, with a 512 MiB fallback
//! when the system has no estimate. A Linux cgroup can lower the snapshot.
//! Admissions use 16 MiB units and at most eight worker threads. File headers
//! guide the estimates; memory use can change as the encoders and other apps run.
//! A job larger than the batch budget runs on its own.
use super::{ComputeMode, Effort, MAX_INPUT_BYTES, OptimizeOptions, Optimizer};
use pixminima_png::PngWork;
use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::{Condvar, Mutex};

const MIB: u64 = 1 << 20;
const MAX_WORKERS: usize = 8;
const QUANTUM: u64 = 16 * MIB;
const GIB: u64 = 1024 * MIB;
const CHUNK_WORKSPACE: u64 = 256 * MIB;

fn budget_units(available: Option<u64>) -> u64 {
    // Leave at least half of the reported available RAM to the system and other
    // applications. The single-job rule still makes progress on smaller hosts.
    let bytes = available.map_or(512 * MIB, |n| (n / 2).min(12 * GIB));
    (bytes / QUANTUM).max(1)
}

fn available_memory() -> Option<u64> {
    use sysinfo::{MemoryRefreshKind, RefreshKind, System};
    let s = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
    .ok()?;
    if s.total_memory() == 0 {
        return None;
    }
    let available = s.available_memory().min(s.total_memory());
    Some(
        s.cgroup_limits()
            .map_or(available, |c| available.min(c.free_memory)),
    )
}

fn jpeg_pixels(header: &[u8]) -> Option<u64> {
    if !header.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut pos = 2;
    while header.get(pos) == Some(&0xff) {
        while header.get(pos) == Some(&0xff) {
            pos += 1;
        }
        let marker = *header.get(pos)?;
        pos += 1;
        let segment = u16::from_be_bytes(header.get(pos..pos + 2)?.try_into().ok()?) as usize;
        if segment < 2 {
            return None;
        }
        if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
            let h = u16::from_be_bytes(header.get(pos + 3..pos + 5)?.try_into().ok()?);
            let w = u16::from_be_bytes(header.get(pos + 5..pos + 7)?.try_into().ok()?);
            return Some(u64::from(w) * u64::from(h));
        }
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        pos += segment;
    }
    None
}

// Recognize static PNG only once IDAT is reached. A long metadata chunk can
// hide acTL beyond the bounded header read, so that case receives the animation
// reservation as well. PNG requires acTL before the first image data chunk.
fn png_frames(header: &[u8]) -> Option<u64> {
    let mut i = 8usize;
    while let Some(chunk) = header.get(i..).and_then(|suffix| suffix.first_chunk::<8>()) {
        let len = u32::from_be_bytes(chunk[..4].try_into().unwrap()) as usize;
        match &chunk[4..] {
            b"IDAT" => return Some(1),
            b"acTL" if len == 8 => {
                return Some(
                    u64::from(u32::from_be_bytes(
                        header.get(i + 8..i + 12)?.try_into().ok()?,
                    ))
                    .max(2),
                );
            }
            _ => i = i.checked_add(12)?.checked_add(len)?,
        }
    }
    None
}

fn admission(header: &[u8], file_size: u64, effort: Effort, budget: u64) -> u64 {
    if file_size > MAX_INPUT_BYTES {
        return budget;
    }
    let be = |b: &[u8]| u64::from(u32::from_be_bytes(b.try_into().unwrap()));
    let base = 48 * MIB + file_size * 5; // original, candidate and verification copies
    let opaque = budget.div_ceil(2);
    let (work, minimum) = if header.starts_with(b"\x89PNG\r\n\x1a\n") && header.len() >= 29 {
        let width = be(&header[16..20]);
        let height = be(&header[20..24]);
        let depth = u64::from(header[24]);
        let channels = match header[25] {
            0 | 3 => 1,
            2 => 3,
            4 => 2,
            6 => 4,
            _ => return budget,
        };
        let pixels = width.saturating_mul(height);
        let raw = (width * channels * depth)
            .div_ceil(8)
            .saturating_add(1)
            .saturating_mul(height);
        let frames = png_frames(header);
        if raw > 128 * MIB {
            // Only the IDAT-only Maximum path accepts these rasters. Keep
            // at most one such file active, retaining a bounded chunk budget
            // on machines with spare memory. Unknown layouts run alone.
            if effort == Effort::Maximum
                && raw <= 192 * MIB
                && depth == 8
                && matches!(header[25], 2 | 6)
                && header[28] == 0
                && frames == Some(1)
            {
                // This path holds no alternate pixel layouts. Account for
                // filtered rows, verification, growing zlib buffers, pending
                // fragments and the caller's own DEFLATE search. Each extra
                // worker still needs its separate workspace reservation.
                return (base + raw * 9 + CHUNK_WORKSPACE)
                    .div_ceil(QUANTUM)
                    .max(budget / 2 + 1)
                    .min(budget);
            }
            return budget;
        }
        // Includes the native raster, filter trials and a canonical RGBA
        // comparison. Maximum retains more alternative filter layouts.
        let factor = match effort {
            Effort::Standard => 12,
            Effort::Balanced | Effort::Thorough => 16,
            Effort::Maximum => 24,
        };
        // Bounded per-image cache for identical filtered grayscale and indexed trials.
        let memo = if matches!(effort, Effort::Thorough | Effort::Maximum)
            && header[25] == 0
            && depth == 8
            && raw <= 512 * 1024
            && header[28] == 0
        {
            5 * MIB
        } else {
            0
        };
        // The optional scalar encoder runs after the main filter search, with
        // one attempt in flight. Reserve its scratch space only for plausible
        // static inputs. A large ancillary chunk may obscure the frame count.
        let lastpng = if effort == Effort::Maximum
            && file_size <= 2 * MIB
            // The encoder caps the raster without the per-row filter bytes.
            // A 512×512 RGBA8 image is exactly at that limit.
            && raw.saturating_sub(height) <= MIB
            && depth == 8
            && matches!(header[25], 2 | 6)
            && header[28] == 0
            && frames.is_none_or(|n| n == 1)
        {
            64 * MIB
        } else {
            0
        };
        let animated = frames != Some(1);
        let frame_storage = if animated {
            raw.saturating_mul(frames.unwrap_or(u64::MAX))
                .min(256 * MIB)
        } else {
            0
        };
        let minimum = if raw > 64 * MIB || (animated && frame_storage >= 32 * MIB) {
            opaque
        } else {
            1
        };
        (
            raw.saturating_mul(factor)
                .saturating_add(pixels.saturating_mul(8))
                .saturating_add(frame_storage.saturating_mul(2))
                .saturating_add(memo)
                .max(lastpng),
            minimum,
        )
    } else if let Some(pixels) = jpeg_pixels(header) {
        // Maximum caches entropy packets within one JPEG. Reserve the AC
        // and DC banks plus transient packet space before admitting helpers.
        let work = if effort == Effort::Maximum {
            pixels.saturating_mul(48).saturating_add(24 * MIB)
        } else {
            pixels.saturating_mul(32)
        };
        (work, 1)
    } else if header.starts_with(b"qoif") && header.len() >= 12 {
        (
            be(&header[4..8])
                .saturating_mul(be(&header[8..12]))
                .saturating_mul(20),
            1,
        )
    } else if header.starts_with(b"8BPS") && header.len() >= 26 {
        let h = be(&header[14..18]);
        let w = be(&header[18..22]);
        let depth = u64::from(u16::from_be_bytes([header[22], header[23]]));
        let ch = u64::from(u16::from_be_bytes([header[12], header[13]]));
        let raw = (w * depth).div_ceil(8).saturating_mul(h).saturating_mul(ch);
        (
            raw.saturating_mul(10),
            if raw >= 64 * MIB { opaque } else { 1 },
        )
    } else if header.starts_with(b"GIF8") && header.len() >= 10 {
        let w = u64::from(u16::from_le_bytes([header[6], header[7]]));
        let h = u64::from(u16::from_le_bytes([header[8], header[9]]));
        (w * h * 24, 1)
    } else {
        // TIFF strips, EXR and layered containers can expand far beyond their
        // compressed header size. Limit concurrent opaque jobs even on a large Mac.
        (512 * MIB, opaque)
    };
    base.saturating_add(work)
        .div_ceil(QUANTUM)
        .clamp(minimum, budget)
}

fn cost(path: &Path, effort: Effort, budget: u64) -> u64 {
    let Ok(mut file) = File::open(path) else {
        return budget;
    };
    let Ok(meta) = file.metadata() else {
        return budget;
    };
    let mut buf = [0; 4096];
    let Ok(n) = file.read(&mut buf) else {
        return budget;
    };
    admission(&buf[..n], meta.len(), effort, budget)
}

struct Pending {
    bins: BTreeMap<u64, VecDeque<usize>>,
    available: u64,
    active_files: usize,
    helpers: usize,
}

fn parallelism() -> usize {
    std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_WORKERS)
}

// A PNG encoder has one such lease for the duration of a round. Each call
// happens on the file worker, after its previous scoped helpers have joined.
// Give priority to queued files. A sole active file can also borrow idle
// slots when none of the remaining files fits until that file is done.
pub(crate) struct PngWorkers<'a> {
    queue: Option<&'a BatchQueue>,
    reserved: Cell<(usize, u64)>,
}

impl<'a> PngWorkers<'a> {
    pub fn new(queue: Option<&'a BatchQueue>) -> Self {
        Self {
            queue,
            reserved: Cell::new((0, 0)),
        }
    }

    pub fn acquire(&self, wanted: usize, bytes: usize) -> usize {
        self.acquire_for(wanted, PngWork::Trial(bytes))
    }

    pub fn acquire_for(&self, wanted: usize, work: PngWork) -> usize {
        let Some(queue) = self.queue else { return 1 };
        let mut p = queue.pending.lock().unwrap_or_else(|e| e.into_inner());
        let (previous, units) = self.reserved.take();
        p.helpers -= previous;
        p.available += units;
        if wanted <= 1 {
            return 1;
        }
        if let Some((&smallest, _)) = p.bins.first_key_value()
            && (p.active_files != 1 || smallest <= p.available)
        {
            // With several files running, a peer finishing could make room
            // for a waiting file. Keep its capacity available. If just one
            // file fits, its synchronous helpers return before it completes.
            return 1;
        }
        let cost = match work {
            // Whole trials retain both incumbent and candidate buffers.
            PngWork::Trial(n) if n <= 32 << 20 => {
                let raw = n as u64;
                16 * MIB + 144 * raw.min(MIB) + 6 * raw
            }
            // One dictionary, search tables and a buffered, ordered result.
            PngWork::Chunk(n) if n <= 1 << 20 => CHUNK_WORKSPACE,
            // One raster, filter scratch, miniz output and growth headroom.
            PngWork::Filter(n) if n <= 128 << 20 => 32 * MIB + 6 * n as u64,
            _ => return 1,
        }
        .div_ceil(QUANTUM);
        let free = queue.capacity.saturating_sub(p.active_files + p.helpers);
        let share = queue.capacity.div_ceil(p.active_files.max(1));
        let extra = (wanted.min(share) - 1)
            .min(free)
            .min((p.available / cost) as usize);
        let units = extra as u64 * cost;
        p.helpers += extra;
        p.available -= units;
        self.reserved.set((extra, units));
        1 + extra
    }
}

impl Drop for PngWorkers<'_> {
    fn drop(&mut self) {
        if self.reserved.get().0 != 0 {
            self.acquire(1, 0);
        }
    }
}

pub struct BatchQueue {
    jobs: usize,
    capacity: usize,
    pending: Mutex<Pending>,
    released: Condvar,
}

impl BatchQueue {
    /// Compatibility constructor for callers that do not supply an effort.
    pub fn new<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Self {
        Self::with_effort(paths, Effort::Maximum)
    }

    /// Reserve estimated workspaces from available RAM at batch start. These
    /// estimates control concurrency; codecs enforce their own per-file bounds.
    pub fn with_effort<'a>(paths: impl IntoIterator<Item = &'a Path>, effort: Effort) -> Self {
        let available = budget_units(available_memory());
        let mut bins = BTreeMap::<u64, VecDeque<usize>>::new();
        let mut jobs = 0;
        for (i, path) in paths.into_iter().enumerate() {
            bins.entry(cost(path, effort, available))
                .or_default()
                .push_back(i);
            jobs += 1;
        }
        Self {
            jobs,
            capacity: parallelism(),
            pending: Mutex::new(Pending {
                bins,
                available,
                active_files: 0,
                helpers: 0,
            }),
            released: Condvar::new(),
        }
    }

    pub fn worker_count(&self) -> usize {
        self.capacity.min(self.jobs)
    }

    /// Acquire the heaviest job that fits in the free workspace estimate.
    pub fn next(&self) -> Option<BatchJob<'_>> {
        let mut p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if p.bins.is_empty() {
                return None;
            }
            let available = p.available;
            if let Some((&units, bucket)) = p.bins.range_mut(..=available).next_back() {
                let index = bucket.pop_front().expect("queued bucket is never empty");
                if bucket.is_empty() {
                    p.bins.remove(&units);
                }
                p.active_files += 1;
                p.available -= units;
                return Some(BatchJob {
                    queue: self,
                    index,
                    units,
                });
            }
            p = self.released.wait(p).unwrap_or_else(|e| e.into_inner());
        }
    }
}

pub struct BatchJob<'a> {
    queue: &'a BatchQueue,
    index: usize,
    units: u64,
}
impl BatchJob<'_> {
    /// Share the batch's memory and CPU budget with this file's PNG searches.
    pub fn optimizer(&self, options: OptimizeOptions, compute: ComputeMode) -> Optimizer<'_> {
        Optimizer {
            options,
            compute,
            queue: Some(self.queue),
            cancel: None,
        }
    }

    pub fn index(&self) -> usize {
        self.index
    }
}
impl Drop for BatchJob<'_> {
    fn drop(&mut self) {
        let mut p = self.queue.pending.lock().unwrap_or_else(|e| e.into_inner());
        p.active_files -= 1;
        p.available += self.units;
        self.queue.released.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png(width: u32, height: u32, kind: &[u8; 4]) -> Vec<u8> {
        let mut header = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        header.extend(width.to_be_bytes());
        header.extend(height.to_be_bytes());
        header.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        header.extend(8u32.to_be_bytes());
        header.extend(kind);
        header.extend(32u32.to_be_bytes());
        header
    }

    #[test]
    fn maximum_budgets_the_sequential_scalar_encoder() {
        let header = png(72, 72, b"IDAT");
        let budget = budget_units(Some(8 * GIB));
        let maximum = admission(&header, 1024, Effort::Maximum, budget);
        assert!(maximum >= (48 + 64) * MIB / QUANTUM);
        let at_limit = png(512, 512, b"IDAT");
        assert_eq!(admission(&at_limit, 1024, Effort::Maximum, budget), maximum);
        let above_limit = png(513, 512, b"IDAT");
        assert!(admission(&above_limit, 1024, Effort::Maximum, budget) < maximum);
        assert!(admission(&header, 1024, Effort::Thorough, budget) < maximum);
        assert!(admission(&png(72, 72, b"acTL"), 1024, Effort::Maximum, budget) < maximum);
    }

    #[test]
    fn oversized_png_repacking_never_admits_two_together() {
        let large = budget_units(Some(32 * GIB));
        let medium = budget_units(Some(6 * GIB));
        let small = budget_units(Some(4 * GIB));
        let image = png(8000, 6000, b"IDAT");
        let reservation = admission(&image, 40 * MIB, Effort::Maximum, large);
        assert!(reservation > large / 2 && reservation < large);
        let one = admission(&image, 40 * MIB, Effort::Maximum, medium);
        assert!(one > medium / 2 && one + 3 * CHUNK_WORKSPACE / QUANTUM <= medium);
        assert_eq!(admission(&image, 40 * MIB, Effort::Maximum, small), small);
        assert_eq!(admission(&image, 40 * MIB, Effort::Thorough, large), large);
        for header in [
            png(8000, 6000, b"acTL"),
            png(8000, 6000, b"iCCP"),
            png(9000, 6000, b"IDAT"),
        ] {
            assert_eq!(admission(&header, 40 * MIB, Effort::Maximum, large), large);
        }
    }

    #[test]
    fn high_resolution_jobs_scale_with_ram_and_effort() {
        let large = budget_units(Some(39 * GIB));
        let small = budget_units(Some(2 * GIB));
        let image = png(3840, 2160, b"IDAT");
        let fast = admission(&image, 24 * MIB, Effort::Standard, large);
        let maximum = admission(&image, 24 * MIB, Effort::Maximum, large);
        assert!(fast < maximum);
        assert!(large / maximum >= MAX_WORKERS as u64);
        assert_eq!(
            small / admission(&image, 24 * MIB, Effort::Maximum, small),
            1
        );
        assert_eq!(budget_units(None), 512 * MIB / QUANTUM);
        assert_eq!(budget_units(Some(0)), 1);
    }

    #[test]
    fn unknown_animation_and_layer_sizes_receive_conservative_reservations() {
        let budget = budget_units(Some(8 * GIB));
        for kind in [b"acTL", b"iCCP"] {
            let data = png(3840, 2160, kind);
            assert!(admission(&data, 90, Effort::Standard, budget) >= budget.div_ceil(2));
        }
        let mut psd = vec![0; 26];
        psd[..4].copy_from_slice(b"8BPS");
        psd[12..14].copy_from_slice(&4u16.to_be_bytes());
        psd[14..18].copy_from_slice(&8192u32.to_be_bytes());
        psd[18..22].copy_from_slice(&8192u32.to_be_bytes());
        psd[22..24].copy_from_slice(&16u16.to_be_bytes());
        assert_eq!(admission(&psd, 100, Effort::Standard, budget), budget);
        assert!(admission(b"II*\0", 50, Effort::Standard, budget) >= budget.div_ceil(2));
        assert_eq!(
            admission(
                &png(u32::MAX, u32::MAX, b"IDAT"),
                100,
                Effort::Maximum,
                budget
            ),
            budget
        );
    }

    #[test]
    fn png_workers_follow_batch_concurrency_memory_and_phase_boundaries() {
        let queue = BatchQueue {
            jobs: 2,
            capacity: 8,
            pending: Mutex::new(Pending {
                bins: BTreeMap::from([(1, (0..2).collect())]),
                available: 100,
                active_files: 0,
                helpers: 0,
            }),
            released: Condvar::new(),
        };
        let first = queue.next().unwrap();
        let a = PngWorkers::new(Some(first.queue));
        assert_eq!(a.acquire(8, 1 << 20), 1); // file waiting
        let second = queue.next().unwrap();
        let b = PngWorkers::new(Some(second.queue));
        assert_eq!(a.acquire(8, 1 << 20), 4);
        assert_eq!(b.acquire(8, 1 << 20), 4);
        assert_eq!(queue.pending.lock().unwrap().helpers, 6);
        drop(b);
        drop(second);
        assert_eq!(a.acquire(8, 1 << 20), 8);
        assert_eq!(a.acquire(2, 1 << 20), 2);
        assert_eq!(a.acquire(8, 33 << 20), 1);
        assert_eq!(a.acquire(8, 32 << 20), 5); // 22 units per helper
        drop(a);
        drop(first);
        let all = queue.pending.lock().unwrap();
        assert_eq!((all.available, all.active_files, all.helpers), (100, 0, 0));
        assert_eq!(PngWorkers::new(None).acquire(8, 4096), 1);
    }

    #[test]
    fn a_single_admitted_file_can_share_idle_cores_without_delaying_the_queue() {
        let queue = BatchQueue {
            jobs: 3,
            capacity: 8,
            pending: Mutex::new(Pending {
                bins: BTreeMap::from([(1, VecDeque::from([0])), (65, (1..3).collect())]),
                available: 128,
                active_files: 0,
                helpers: 0,
            }),
            released: Condvar::new(),
        };
        let large = queue.next().unwrap();
        let pool = PngWorkers::new(Some(large.queue));
        let chunk = PngWork::Chunk(1 << 20);
        assert_eq!(large.index(), 1);
        assert_eq!(pool.acquire_for(8, chunk), 1); // small file fits now
        let small = queue.next().unwrap();
        assert_eq!(small.index(), 0);
        assert_eq!(pool.acquire_for(8, chunk), 1); // peer still active
        drop(small);
        // The second 65-unit file cannot fit in 63 units. Three 16-unit
        // helpers can be lent and returned before admission becomes possible.
        assert_eq!(pool.acquire_for(8, chunk), 4);
        assert_eq!(pool.acquire_for(1, chunk), 1);
        assert_eq!(queue.pending.lock().unwrap().available, 63);
        drop(pool);
        drop(large);
        let last = queue.next().unwrap();
        assert_eq!(last.index(), 2);
        drop(last);
        let finished = queue.pending.lock().unwrap();
        assert_eq!(
            (finished.active_files, finished.helpers, finished.available),
            (0, 0, 128)
        );
    }

    #[test]
    fn chunk_and_filter_grants_respect_their_own_memory_limits() {
        let queue = BatchQueue {
            jobs: 1,
            capacity: 8,
            pending: Mutex::new(Pending {
                bins: BTreeMap::from([(1, VecDeque::from([0]))]),
                available: 33,
                active_files: 0,
                helpers: 0,
            }),
            released: Condvar::new(),
        };
        let job = queue.next().unwrap();
        let pool = PngWorkers::new(Some(job.queue));
        // 512 MiB left. Two chunk helpers fit. Whole trials are still
        // forbidden above 32 MiB even if a chunk of that image could fit.
        assert_eq!(pool.acquire_for(8, PngWork::Chunk(1 << 20)), 3);
        assert_eq!(queue.pending.lock().unwrap().available, 0);
        assert_eq!(pool.acquire_for(8, PngWork::Trial(36 << 20)), 1);
        assert_eq!(pool.acquire_for(4, PngWork::Filter(36 << 20)), 3);
        assert_eq!(pool.acquire_for(4, PngWork::Filter(128 << 20)), 1);
        assert_eq!(pool.acquire_for(8, PngWork::Chunk((1 << 20) + 1)), 1);
        assert_eq!(pool.acquire_for(8, PngWork::Filter(usize::MAX)), 1);
        assert_eq!(queue.pending.lock().unwrap().available, 32);
        assert_eq!(pool.acquire_for(2, PngWork::Chunk(1 << 20)), 2);
        drop(pool);
        drop(job);
        let finished = queue.pending.lock().unwrap();
        assert_eq!(finished.available, 33);
        assert_eq!(finished.helpers, 0);
    }

    #[test]
    fn admitted_jobs_fit_and_each_finishes_once() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let bins = BTreeMap::from([
            (1, (0..8).collect()),
            (2, (8..11).collect()),
            (4, (11..14).collect()),
            (8, (14..16).collect()),
        ]);
        const TOTAL_UNITS: u64 = 8;
        let queue = BatchQueue {
            jobs: 16,
            capacity: 8,
            pending: Mutex::new(Pending {
                bins,
                available: TOTAL_UNITS,
                active_files: 0,
                helpers: 0,
            }),
            released: Condvar::new(),
        };
        let running = AtomicU64::new(0);
        let done = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    while let Some(j) = queue.next() {
                        assert!(
                            running.fetch_add(j.units, Ordering::SeqCst) + j.units <= TOTAL_UNITS
                        );
                        done.lock().unwrap().push(j.index());
                        std::thread::yield_now();
                        running.fetch_sub(j.units, Ordering::SeqCst);
                    }
                });
            }
        });
        let mut done = done.into_inner().unwrap();
        done.sort_unstable();
        assert_eq!(done, (0..16).collect::<Vec<_>>());
    }
}
