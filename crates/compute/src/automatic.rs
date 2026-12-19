//! Per-process crossover calibration on actual RGBA8 images. Comparisons include
//! upload, dispatch, readback and synchronization. A busy GPU leaves work to the CPU.
use super::{cpu, metal};
use std::sync::Mutex;
use std::time::Instant;

const MIN_BYTES: usize = 2 << 20;
const BUCKETS: usize = 7 * 3;

#[derive(Clone, Copy, Default)]
struct Profile {
    visits: u32,
    samples: u8,
    wins: u8,
    testing: bool,
    enabled: bool,
    mismatch: bool,
}
static HISTORY: Mutex<[Profile; BUCKETS]> = Mutex::new(
    [Profile {
        visits: 0,
        samples: 0,
        wins: 0,
        testing: false,
        enabled: false,
        mismatch: false,
    }; BUCKETS],
);

fn bucket(bytes: usize, w: usize, h: usize) -> Option<usize> {
    if bytes < MIN_BYTES || w < 64 || h < 64 {
        return None;
    }
    let size = (bytes / MIN_BYTES).ilog2().min(6) as usize;
    let shape = if w > h.saturating_mul(3) {
        0
    } else if h > w.saturating_mul(3) {
        2
    } else {
        1
    };
    Some(3 * size + shape)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Route {
    Cpu,
    Metal,
    Measure,
}

#[derive(Clone, Copy)]
enum Sample {
    Faster,
    SlowerOrUnavailable,
    Mismatch,
}

impl Profile {
    fn route(&mut self) -> Route {
        self.visits = self.visits.saturating_add(1);
        if self.mismatch || self.testing || self.visits < 3 {
            return Route::Cpu;
        }
        if self.samples < 3 || self.visits.is_multiple_of(96) {
            self.testing = true;
            if self.samples == 3 {
                self.samples = 0;
                self.wins = 0;
            }
            return Route::Measure;
        }
        if self.enabled {
            Route::Metal
        } else {
            Route::Cpu
        }
    }
    fn record(&mut self, sample: Sample) {
        self.testing = false;
        // A disagreement is a correctness failure. Two fast samples must
        // never outvote it, even when recalibrating an enabled bucket.
        if matches!(sample, Sample::Mismatch) {
            self.mismatch = true;
            self.enabled = false;
            return;
        }
        self.samples += 1;
        self.wins += u8::from(matches!(sample, Sample::Faster));
        if self.samples == 3 {
            self.enabled = self.wins >= 2;
        }
    }
}

pub(super) fn choose(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    let host = || cpu::rows(data, w);
    let Some(class) = bucket(data.len(), w, h) else {
        return host();
    };
    let route = HISTORY
        .lock()
        .map(|mut state| state[class].route())
        .unwrap_or(Route::Cpu);
    match route {
        Route::Cpu => host(),
        Route::Metal => metal::try_choose(data, w, h).unwrap_or_else(host),
        Route::Measure => {
            // Initialize the pipeline once. A single isolated photo never pays for it.
            let gpu = metal::ready()
                .then(|| {
                    let start = Instant::now();
                    metal::try_choose(data, w, h).map(|rows| (rows, start.elapsed()))
                })
                .flatten();
            let start = Instant::now();
            let cpu = host();
            let cpu_time = start.elapsed();
            let sample = match gpu {
                Some((rows, _)) if rows != cpu => Sample::Mismatch,
                Some((_, time)) if time.as_nanos() * 5 < cpu_time.as_nanos() * 4 => Sample::Faster,
                _ => Sample::SlowerOrUnavailable,
            };
            if let Ok(mut state) = HISTORY.lock() {
                state[class].record(sample);
            }
            cpu
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_large_inputs_require_two_measured_wins() {
        assert_eq!(bucket(4096, 32, 32), None);
        assert_eq!(bucket(1 << 20, 8192, 32), None);
        let mut profile = Profile::default();
        for outcome in [Route::Cpu, Route::Cpu, Route::Measure, Route::Cpu] {
            assert_eq!(profile.route(), outcome);
        }
        profile.record(Sample::Faster);
        assert_eq!(profile.route(), Route::Measure);
        profile.record(Sample::SlowerOrUnavailable);
        assert_eq!(profile.route(), Route::Measure);
        profile.record(Sample::Faster);
        assert_eq!(profile.route(), Route::Metal);
        profile.visits = 95;
        assert_eq!(profile.route(), Route::Measure);
        profile.record(Sample::SlowerOrUnavailable);
        assert_eq!(profile.route(), Route::Measure);
        profile.record(Sample::Faster);
        assert_eq!(profile.route(), Route::Measure);
        profile.record(Sample::SlowerOrUnavailable);
        assert_eq!(profile.route(), Route::Cpu);
    }

    #[test]
    fn scoring_mismatch_disables_the_bucket_even_after_two_wins() {
        let mut profile = Profile {
            visits: 95,
            samples: 3,
            wins: 3,
            enabled: true,
            ..Profile::default()
        };
        for sample in [Sample::Faster, Sample::Faster, Sample::Mismatch] {
            assert_eq!(profile.route(), Route::Measure);
            profile.record(sample);
        }
        for _ in 0..192 {
            assert_eq!(profile.route(), Route::Cpu);
        }
    }
}
