//! PixMinima's bounded scheduling of independent DEFLATE chunk searches.
//! Keep std local: the fork's default-features=false arithmetic is part of
//! the encoded byte stream.
extern crate std;

#[allow(unexpected_cfgs, reason = "Verus-only contracts in window.rs")]
mod window;

use self::std::thread;
use super::{
    BitwiseWriter, BlockType, DeflateEncoder, Error, Options, Write, ZOPFLI_WINDOW_SIZE,
    blocksplit_attempt, stop_to_error,
};
use alloc::vec::Vec;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicUsize, Ordering};
use enough::Stop;

impl<W: Write> BitwiseWriter<W> {
    fn append_bytes_at_offset(&mut self, data: &[u8]) -> Result<(), Error> {
        let mut words = data.chunks_exact(4);
        for word in &mut words {
            self.add_bits(u32::from_le_bytes(word.try_into().unwrap()), 32)?;
        }
        for &byte in words.remainder() {
            self.add_bits(u32::from(byte), 8)?;
        }
        Ok(())
    }

    // Only the first stored block depends on the incoming bit offset. Its
    // three header bits are followed by zero padding up to the next byte.
    // From LEN onwards all following block boundaries align with the local
    // writer. Without a stored block every full byte keeps the same offset.
    fn append_chunk(&mut self, part: BitwiseWriter<Vec<u8>>) -> Result<(), Error> {
        if self.bp == 0 {
            self.add_bytes(&part.out)?;
        } else if let Some((pos, bits)) = part.first_alignment {
            self.append_bytes_at_offset(&part.out[..pos])?;
            let (tail, suffix) = window::split(&part.out, pos, bits);
            if bits != 0 {
                self.add_bits(tail, bits)?;
            }
            self.finish_partial_bits()?;
            self.add_bytes(&part.out[suffix..])?;
        } else {
            self.append_bytes_at_offset(&part.out)?;
        }
        self.add_bits(part.buf as u32, part.bp)
    }
}

/// Encode a slice with the exact boundaries of successive
/// [`DeflateEncoder`] writes of `chunk_bytes`. The caller owns the sink
/// and joins all workers before releasing the corresponding reservation.
///
/// Before each wave `workers` receives the number of useful workers
/// including the caller, up to eight. Return the number granted. One or
/// zero requests serial processing. Discard the sink on error or cancellation.
pub fn deflate_chunks<W: Write>(
    options: Options,
    data: &[u8],
    chunk_bytes: NonZeroUsize,
    sink: W,
    stop: &dyn Stop,
    mut workers: impl FnMut(usize) -> usize,
) -> Result<W, Error> {
    let size = chunk_bytes.get();
    stop.check().map_err(stop_to_error)?;
    if options.block_type != BlockType::Dynamic || data.len() <= size {
        let mut encoder = DeflateEncoder::with_stop(options, sink, stop);
        for chunk in data.chunks(size) {
            encoder.write_all(chunk)?;
        }
        return Ok(encoder.finish()?.into_inner());
    }

    let mut writer = BitwiseWriter::new(sink);
    let count = data.len().div_ceil(size);
    let view = |i: usize| {
        // Exactly DeflateEncoder::set_chunk's history and relative positions.
        let (history, start, end) = window::bounds(data.len(), i, size, ZOPFLI_WINDOW_SIZE);
        (&data[history..end], start - history)
    };
    let mut next = 0;
    while next < count {
        stop.check().map_err(stop_to_error)?;
        let limit = (count - next).min(8);
        let granted = workers(limit).clamp(1, limit);
        stop.check().map_err(stop_to_error)?;
        if granted == 1 {
            let (data, start) = view(next);
            blocksplit_attempt(
                &options,
                next + 1 == count,
                data,
                start,
                data.len(),
                &mut writer,
                stop,
            )?;
            next += 1;
            continue;
        }
        // The atomic cursor distributes uneven searches. Only encoded
        // bytes wait for their turn, never a full LZ77 workspace.
        let end = next + (count - next).min(4 * granted);
        let cursor = AtomicUsize::new(next);
        let work = || {
            let mut ready = Vec::new();
            loop {
                let i = cursor.fetch_add(1, Ordering::Relaxed);
                if i >= end {
                    break;
                }
                stop.check().map_err(stop_to_error)?;
                let (data, start) = view(i);
                let mut part = BitwiseWriter::new(Vec::new());
                blocksplit_attempt(
                    &options,
                    i + 1 == count,
                    data,
                    start,
                    data.len(),
                    &mut part,
                    stop,
                )?;
                ready.push((i, part));
            }
            Ok::<_, Error>(ready)
        };
        let mut ready = thread::scope(|scope| {
            let mut handles = Vec::with_capacity(granted - 1);
            for _ in 1..granted {
                let Ok(handle) = thread::Builder::new().spawn_scoped(scope, work) else {
                    break;
                };
                handles.push(handle);
            }
            // Even when all spawns fail, the caller drains the queue.
            let mut ready = work()?;
            for handle in handles {
                ready.extend(
                    handle
                        .join()
                        .unwrap_or_else(|e| self::std::panic::resume_unwind(e))?,
                );
            }
            Ok::<_, Error>(ready)
        })?;
        stop.check().map_err(stop_to_error)?;
        ready.sort_unstable_by_key(|&(index, _)| index);
        for (i, part) in ready {
            debug_assert_eq!(i, next);
            writer.append_chunk(part)?;
            next += 1;
        }
        debug_assert_eq!(next, end);
    }
    writer.finish_partial_bits()?;
    Ok(writer.out)
}
