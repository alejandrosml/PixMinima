//! Bounded scheduling for independent encoders. The selector and the worker
//! budget both stay on the caller's thread, including for GPU-backed choices.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

pub(super) type Workers<'a> = dyn Fn(usize, usize) -> usize + 'a;

pub(super) fn serial(_: usize, _: usize) -> usize {
    1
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

// Each job can only replace the incumbent with a strictly smaller, verified
// stream. Each worker visits indices in ascending order, so comparing local
// winners by (size, index) gives exactly the serial result, including ties.
pub(super) fn run(
    best: &mut Vec<u8>,
    bytes: usize,
    workers: &Workers<'_>,
    count: usize,
    attempt: impl Fn(usize, &mut Vec<u8>) + Sync,
) {
    let useful = count.min(limit(bytes)).max(1);
    let granted = workers(useful, bytes).clamp(1, useful);
    if granted == 1 {
        for i in 0..count {
            attempt(i, best);
        }
        return;
    }

    let next = AtomicUsize::new(0);
    let work = || {
        let mut local = best.clone();
        let mut winner = usize::MAX;
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= count {
                break;
            }
            let before = local.len();
            attempt(i, &mut local);
            if local.len() < before {
                winner = i;
            }
        }
        (local, winner)
    };
    *best = thread::scope(|scope| {
        // A failed spawn leaves its work on the queue for the caller.
        let mut handles = Vec::new();
        for _ in 1..granted {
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
    workers(1, bytes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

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
                &|n, bytes| {
                    requests.borrow_mut().push((n, bytes));
                    grant
                },
                sizes.len(),
                |i, local| {
                    seen[i].fetch_add(1, Ordering::Relaxed);
                    if sizes[i] < local.len() {
                        *local = vec![i as u8; sizes[i]];
                    }
                },
            );
            assert_eq!(best, [5; 9]);
            assert!(seen.iter().all(|n| n.load(Ordering::Relaxed) == 1));
            let mut expected = vec![(8, 16 * 1024)];
            if grant > 1 {
                expected.push((1, 16 * 1024));
            }
            assert_eq!(requests.into_inner(), expected);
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
