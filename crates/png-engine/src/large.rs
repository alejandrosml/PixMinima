//! Large non-interlaced RGB8 and RGBA8 stills in Maximum.
//!
//! Every possible sample byte is valid. With an unchanged IHDR, equality
//! of the validated, inflated scanlines (including every filter ID) implies
//! equality of every sample, including the colors of fully transparent pixels.
//! Keep all non-IDAT chunks byte for byte and do not build alternative rasters.

use super::{Image, inflate, maximum, trials, zopfli_thorough};

pub(super) fn repack(
    input: &[u8],
    image: &Image<'_>,
    stride: usize,
    workers: &trials::Workers<'_>,
) -> Result<Vec<u8>, String> {
    let mut best = image.compressed(&image.streams[0]);
    let size = stride
        .checked_mul(image.header.height)
        .ok_or("PNG raster overflow")?;
    let filtered = inflate(&best, size)?;
    if filtered.chunks_exact(stride).any(|row| row[0] > 4) {
        return Err("Invalid PNG row filter".into());
    }
    if image.preserve_entire_file {
        return Ok(input.to_vec());
    }
    let mut consider = |candidate: Vec<u8>| {
        if candidate.len() < best.len()
            && inflate(&candidate, size).is_ok_and(|bytes| bytes == filtered)
        {
            best = candidate;
        }
    };
    workers.check()?;
    if let Some(candidate) = maximum::rank_stream(&filtered, 9, Some(workers.stop())) {
        consider(candidate);
    }
    workers.check()?;
    if let Ok(candidate) = zopfli_thorough(&filtered, Some(workers)) {
        consider(candidate);
    }
    workers.check()?;
    drop(filtered);
    let output = image.rebuild(&[best], input.len());
    Ok(if output.len() < input.len() {
        output
    } else {
        input.to_vec()
    })
}
