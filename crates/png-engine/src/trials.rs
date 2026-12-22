//! Bounded scheduling for independent encoders. The selector and the worker
//! budget both stay on the caller's thread, including for GPU-backed choices.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

/// Peak input size per task for each independent phase of a PNG search.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PngWork {
    /// Full encoder trial with an incumbent and a filtered raster.
    Trial(usize),
    /// Search on one borrowed DEFLATE chunk and its sliding dictionary.
    Chunk(usize),
    /// Filter one raster and evaluate its zlib size with miniz.
    Filter(usize),
}

impl PngWork {
    pub(super) fn bytes(self) -> usize {
        match self {
            Self::Trial(n) | Self::Chunk(n) | Self::Filter(n) => n,
        }
    }
}

pub(super) struct Workers<'a> {
    grant: &'a dyn Fn(usize, PngWork) -> usize,
    cancel: Option<&'a AtomicBool>,
}

// Only this thread-safe view crosses into a chunk search. The callback
// itself can hold a non-Sync batch reservation on the file thread.
#[derive(Clone, Copy)]
pub(super) struct Stop<'a>(Option<&'a AtomicBool>);

impl Stop<'_> {
    pub(super) fn cancelled(self) -> bool {
        self.0.is_some_and(|stop| stop.load(Ordering::Acquire))
    }
}

impl zenzop::Stop for Stop<'_> {
    fn check(&self) -> Result<(), zenzop::StopReason> {
        if self.cancelled() {
            Err(zenzop::StopReason::Cancelled)
        } else {
            Ok(())
        }
    }
}

impl<'a> Workers<'a> {
    pub(super) fn stop(&self) -> Stop<'a> {
        Stop(self.cancel)
    }
    pub(super) const fn new(
        grant: &'a dyn Fn(usize, PngWork) -> usize,
        cancel: Option<&'a AtomicBool>,
    ) -> Self {
        Self { grant, cancel }
    }

    pub(super) fn cancelled(&self) -> bool {
        self.stop().cancelled()
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if self.cancelled() {
            Err("PNG processing cancelled".into())
        } else {
            Ok(())
        }
    }
}

pub(super) const SERIAL: Workers<'static> = Workers::new(&serial, None);

pub(super) fn serial<T>(_: usize, _: T) -> usize {
    1
}

// Only the file thread may borrow workers. An unwind must not strand the
// reservation if the caller catches an error and continues with another plan.
pub(super) struct Lease<'a> {
    workers: &'a Workers<'a>,
    work: PngWork,
    pub(super) count: usize,
}

impl<'a> Lease<'a> {
    pub(super) fn new(workers: &'a Workers<'a>, useful: usize, work: PngWork) -> Self {
        Self {
            workers,
            work,
            count: (workers.grant)(useful, work).clamp(1, useful),
        }
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if self.count > 1 {
            (self.workers.grant)(1, self.work);
        }
    }
}

fn limit(bytes: usize) -> usize {
    const MIB: usize = 1024 * 1024;
    if !(16 * 1024..=32 * MIB).contains(&bytes) {
        1
    } else if bytes > 16 * MIB {
        2
    } else if bytes > 4 * MIB {
        4
    } else {
        8
    }
}

// Each slice is one bounded wave. Only its mapping is parallel. The caller
// consumes in source order so that duplicate layouts and ties are stable.
pub(super) fn ordered<T: Sync, R: Send>(
    jobs: &[T],
    map: impl Fn(&T) -> R + Sync,
    mut accept: impl FnMut(R),
) {
    let Some((first, rest)) = jobs.split_first() else {
        return;
    };
    if rest.is_empty() {
        accept(map(first));
        return;
    }
    let map = &map;
    thread::scope(|scope| {
        let mut handles = Vec::with_capacity(rest.len());
        for job in rest {
            let Ok(handle) = thread::Builder::new().spawn_scoped(scope, move || map(job)) else {
                break;
            };
            handles.push(handle);
        }
        let pending = &rest[handles.len()..];
        accept(map(first));
        for handle in handles {
            accept(
                handle
                    .join()
                    .unwrap_or_else(|e| std::panic::resume_unwind(e)),
            );
        }
        // A failed spawn still leaves its work with the caller.
        for job in pending {
            accept(map(job));
        }
    });
}

// Each job can only replace the incumbent with a strictly smaller, verified
// stream. Each worker visits indices in ascending order, so comparing local
// winners by (size, index) gives exactly the serial result, including ties.
//
// If the encoders themselves run in parallel, none of them may also borrow
// workers for internal chunks. A serial trial can borrow the file's budget.
pub(super) fn run(
    best: &mut Vec<u8>,
    bytes: usize,
    workers: &Workers<'_>,
    count: usize,
    attempt: impl Fn(usize, &mut Vec<u8>, Option<&Workers<'_>>) + Sync,
) {
    if workers.cancelled() {
        return;
    }
    let useful = count.min(limit(bytes)).max(1);
    let lease = Lease::new(workers, useful, PngWork::Trial(bytes));
    if lease.count == 1 {
        for i in 0..count {
            if workers.cancelled() {
                break;
            }
            attempt(i, best, Some(workers));
        }
        return;
    }

    let next = AtomicUsize::new(0);
    let cancel = workers.cancel;
    let work = || {
        // Even when outer trials already occupy the file's CPU budget,
        // keep polling the shared cancellation flag inside long searches.
        // These private callbacks cannot reserve more workers.
        let serial_budget = cancel.map(|stop| Workers::new(&serial, Some(stop)));
        let mut local = best.clone();
        let mut winner = usize::MAX;
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= count || cancel.is_some_and(|stop| stop.load(Ordering::Acquire)) {
                break;
            }
            let before = local.len();
            attempt(i, &mut local, serial_budget.as_ref());
            if local.len() < before {
                winner = i;
            }
        }
        (local, winner)
    };
    *best = thread::scope(|scope| {
        // A failed spawn leaves its work on the queue for the caller.
        let mut handles = Vec::new();
        for _ in 1..lease.count {
            let Ok(handle) = thread::Builder::new().spawn_scoped(scope, work) else {
                break;
            };
            handles.push(handle);
        }
        let mut result = work();
        for handle in handles {
            let other = handle
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e));
            if (other.0.len(), other.1) < (result.0.len(), result.1) {
                result = other;
            }
        }
        result.0
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn parallel_trials_share_cancellation_without_nested_helpers() {
        let cancelled = AtomicBool::new(false);
        let seen = AtomicUsize::new(0);
        let worker = std::thread::current().id();
        let grant = |n, work| {
            assert_eq!(std::thread::current().id(), worker);
            assert_eq!(work, PngWork::Trial(65536));
            n
        };
        let workers = Workers::new(&grant, Some(&cancelled));
        run(&mut vec![0], 65536, &workers, 8, |_, _, budget| {
            let budget = budget.expect("cancellable internal search");
            let permit = Lease::new(budget, 8, PngWork::Chunk(262144));
            assert_eq!(permit.count, 1);
            cancelled.store(true, Ordering::Release);
            assert!(budget.check().is_err());
            seen.fetch_add(1, Ordering::Relaxed);
        });
        assert!(seen.load(Ordering::Relaxed) >= 1);
    }

    #[test]
    fn exact_once_in_order_of_preference_with_a_bounded_budget() {
        let sizes = [19, 12, 14, 11, 12, 9, 9, 9, 15, 11, 9];
        for grant in [0, 1, 2, 4, usize::MAX] {
            let requests = RefCell::new(Vec::new());
            let seen = sizes.map(|_| AtomicUsize::new(0));
            let mut best = vec![255; 20];
            run(
                &mut best,
                16 * 1024,
                &Workers::new(
                    &|n, bytes| {
                        requests.borrow_mut().push((n, bytes));
                        grant
                    },
                    None,
                ),
                sizes.len(),
                |i, local, budget| {
                    assert_eq!(budget.is_some(), grant <= 1);
                    seen[i].fetch_add(1, Ordering::Relaxed);
                    if sizes[i] < local.len() {
                        *local = vec![i as u8; sizes[i]];
                    }
                },
            );
            assert_eq!(best, [5; 9]);
            assert!(seen.iter().all(|n| n.load(Ordering::Relaxed) == 1));
            let mut expected = vec![(8, PngWork::Trial(16 * 1024))];
            if grant > 1 {
                expected.push((1, PngWork::Trial(16 * 1024)));
            }
            assert_eq!(requests.into_inner(), expected);
        }
    }

    #[test]
    fn a_panicking_trial_joins_all_helpers_and_returns_its_reservation() {
        let calls = RefCell::new(Vec::new());
        let active = AtomicUsize::new(0);
        struct Running<'a>(&'a AtomicUsize);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(
                &mut vec![0; 8],
                65_536,
                &Workers::new(
                    &|n, work| {
                        assert_eq!(active.load(Ordering::SeqCst), 0);
                        calls.borrow_mut().push((n, work));
                        n
                    },
                    None,
                ),
                4,
                |i, _, budget| {
                    assert!(budget.is_none());
                    active.fetch_add(1, Ordering::SeqCst);
                    let _running = Running(&active);
                    assert_ne!(i, 1, "simulated encoder failure");
                },
            );
        }));
        assert!(result.is_err());
        assert_eq!(active.load(Ordering::SeqCst), 0);
        let trial = PngWork::Trial(65_536);
        assert_eq!(calls.into_inner(), [(4, trial), (1, trial)]);
    }

    #[test]
    fn every_wave_reports_results_in_input_order() {
        for n in 0..=8 {
            let jobs: Vec<_> = (0..n).rev().collect();
            let mut out = Vec::new();
            ordered(&jobs, |&i| i, |result| out.push(result));
            assert_eq!(out, jobs);
        }
    }

    #[test]
    fn small_and_large_inputs_limit_concurrency() {
        let mib = 1024 * 1024;
        assert_eq!(limit(16 * 1024 - 1), 1);
        assert_eq!(limit(4 * mib), 8);
        assert_eq!(limit(4 * mib + 1), 4);
        assert_eq!(limit(16 * mib + 1), 2);
        assert_eq!(limit(32 * mib + 1), 1);
    }
}
