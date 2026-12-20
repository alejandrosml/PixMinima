use super::{MAX_PIXELS, take};

#[derive(Default)]
struct Frame<'a> {
    metadata: Vec<(u8, &'a [u8])>,
    quantization: Vec<&'a [u8]>,
    layout: Option<&'a [u8]>,
    keep_original: bool,
    tables: Vec<(std::ops::Range<usize>, &'a [u8])>,
}

// Follow entropy-coded scans instead of looking for a raw FF D9. EXIF often
// contains a complete embedded thumbnail and its own EOI.
fn inspect(data: &[u8]) -> Result<Frame<'_>, String> {
    let mut f = Frame::default();
    let mut p = 2;
    let mut entropy = false;
    let mut scans = 0;
    let mut segments = 0;
    loop {
        if entropy {
            let offset = data
                .get(p..)
                .and_then(|s| s.iter().position(|&b| b == 0xff))
                .ok_or("JPEG scan has no end marker")?;
            p += offset;
        }
        let marker_start = p;
        if take(data, &mut p, 1)?[0] != 0xff {
            return Err("Invalid JPEG marker".into());
        }
        while data.get(p) == Some(&0xff) {
            p += 1;
        }
        let marker = take(data, &mut p, 1)?[0];
        if entropy && (marker == 0 || (0xd0..=0xd7).contains(&marker)) {
            continue;
        }
        entropy = false;
        segments += 1;
        if segments > 65_536 {
            return Err("Too many JPEG segments".into());
        }
        if marker == 0xd9 {
            if scans == 0 || f.layout.is_none() {
                return Err("JPEG has no image scan".into());
            }
            // MPO, gain maps and Motion Photos can append additional objects.
            f.keep_original |= p != data.len();
            return Ok(f);
        }
        if matches!(marker, 0 | 1 | 0xd0..=0xd8) {
            return Err("Unexpected JPEG marker".into());
        }
        let n = take(data, &mut p, 2)?;
        let size = usize::from(u16::from_be_bytes([n[0], n[1]]))
            .checked_sub(2)
            .ok_or("Invalid JPEG segment length")?;
        let payload = take(data, &mut p, size)?;
        match marker {
            0xda => {
                entropy = true;
                scans += 1;
            }
            0xdb => f.quantization.push(payload),
            0xc0..=0xc2 => {
                if f.layout.replace(payload).is_some() {
                    return Err("Multiple JPEG frame headers".into());
                }
                // The coefficient writer numbers components from 1 and uses
                // 1x1 sampling for grayscale. Leave other layouts intact rather
                // than normalizing the SOF and failing the strict comparison.
                if let Some(components) = payload.get(6..)
                    && components.len() == 3 * usize::from(payload[5])
                {
                    f.keep_original |=
                        components
                            .as_chunks::<3>()
                            .0
                            .iter()
                            .enumerate()
                            .any(|(i, c)| {
                                usize::from(c[0]) != i + 1 || (payload[5] == 1 && c[1] != 0x11)
                            });
                }
            }
            // Other coding modes are valid, but not supported by the coefficient codec.
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                f.layout = Some(payload);
                f.keep_original = true;
            }
            0xe0..=0xef | 0xfe => {
                f.metadata.push((marker, payload));
                // These common self-contained formats do not refer to other top-level objects.
                // Leave unknown vendor segments and signed/compound containers alone.
                let ordinary = match marker {
                    0xe0 => payload.starts_with(b"JFIF\0") || payload.starts_with(b"JFXX\0"),
                    0xe1 => {
                        payload.starts_with(b"Exif\0\0")
                            || (payload.starts_with(b"http://ns.adobe.com/xap/1.0/\0")
                                && ![
                                    b"MotionPhoto".as_slice(),
                                    b"MicroVideo",
                                    b"hdr-gain-map",
                                    b"Container:Directory",
                                    b"C2PA",
                                ]
                                .iter()
                                .any(|word| payload.windows(word.len()).any(|s| s == *word)))
                    }
                    0xe2 => payload.starts_with(b"ICC_PROFILE\0"),
                    0xec => adobe_ducky(payload),
                    0xee => payload.starts_with(b"Adobe"),
                    0xfe => true,
                    _ => false,
                };
                f.keep_original |= !ordinary;
            }
            0xc4 => f.tables.push((marker_start..p, payload)),
            0xdd => {}
            _ => f.keep_original = true,
        }
    }
}

// Photoshop's Save-for-Web APP12 stores self-contained quality, comments,
// and copyright records, each prefixed by its byte length.
fn adobe_ducky(payload: &[u8]) -> bool {
    let Some(mut rest) = payload.strip_prefix(b"Ducky") else {
        return false;
    };
    while rest.len() >= 2 {
        let tag = u16::from_be_bytes([rest[0], rest[1]]);
        rest = &rest[2..];
        if tag == 0 {
            return rest.is_empty();
        }
        if !matches!(tag, 1..=3) || rest.len() < 2 {
            return false;
        }
        let len = usize::from(u16::from_be_bytes([rest[0], rest[1]]));
        let Some(tail) = rest.get(2 + len..) else {
            return false;
        };
        rest = tail;
    }
    false
}

fn emit_tables(out: &mut Vec<u8>, payload: &mut Vec<u8>) {
    if payload.is_empty() {
        return;
    }
    out.extend([0xff, 0xc4]);
    out.extend(((payload.len() + 2) as u16).to_be_bytes());
    out.append(payload);
}

// The entropy bits stay byte-identical. JPEG allows multiple tables per DHT
// and keeps table slots alive across scans until the next definition.
fn compact_tables(data: &[u8], frame: &Frame<'_>) -> Result<Vec<u8>, String> {
    let mut active: [Option<&[u8]>; 8] = [None; 8];
    let mut out = Vec::with_capacity(data.len());
    let mut pending = Vec::new();
    let mut cursor = 0;
    for (range, mut tables) in frame.tables.iter().map(|(r, t)| (r, *t)) {
        if cursor != range.start {
            emit_tables(&mut out, &mut pending);
            out.extend_from_slice(&data[cursor..range.start]);
        }
        while !tables.is_empty() {
            let header = tables.get(..17).ok_or("Incomplete JPEG Huffman table")?;
            let class = header[0] >> 4;
            let id = header[0] & 15;
            if class > 1 || id > 3 {
                return Err("Unsupported JPEG Huffman table ID".into());
            }
            let len = 17 + header[1..].iter().map(|&b| usize::from(b)).sum::<usize>();
            let table = tables.get(..len).ok_or("Truncated JPEG Huffman alphabet")?;
            let slot = &mut active[usize::from(class * 4 + id)];
            if *slot != Some(table) {
                if pending.len() + len > 65533 {
                    emit_tables(&mut out, &mut pending);
                }
                pending.extend_from_slice(table);
                *slot = Some(table);
            }
            tables = &tables[len..];
        }
        cursor = range.end;
    }
    emit_tables(&mut out, &mut pending);
    out.extend_from_slice(&data[cursor..]);
    Ok(out)
}

fn decode(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder = jpeg_decoder::Decoder::new(data);
    decoder.set_max_decoding_buffer_size(MAX_PIXELS * 4);
    decoder
        .decode()
        .map_err(|e| format!("JPEG verification: {e}"))
}

pub(crate) fn optimize(data: &[u8], thorough: bool) -> Result<Vec<u8>, String> {
    encode(
        data,
        if thorough {
            smallpeg::optimize_jpeg_with
        } else {
            smallpeg::optimize_jpeg_baseline_with
        },
    )
}

fn limits_for(data: &[u8], frame: &Frame<'_>) -> Result<Option<smallpeg::Limits>, String> {
    if frame.keep_original {
        return Ok(None);
    }
    let Some(info) = smallpeg::jpeg_info(data) else {
        return Ok(None);
    };
    if u64::from(info.width) * u64::from(info.height) > MAX_PIXELS as u64 {
        return Err("JPEG exceeds pixel limit".into());
    }
    Ok(Some(
        smallpeg::Limits::default()
            .max_pixels(MAX_PIXELS as u64)
            .max_scans(96),
    ))
}

pub(crate) fn optimize_maximum(data: &[u8]) -> Result<Vec<u8>, String> {
    let before = inspect(data)?;
    let Some(limits) = limits_for(data, &before)? else {
        return Ok(data.to_vec());
    };

    // Price every delivered stream after DHT compaction. Only the shortest
    // needs to be decoded again. A failed verification replays the independent
    // legacy paths so a bad optional candidate cannot hide a valid runner-up.
    let mut best = None::<Vec<u8>>;
    let mut consider = |file: &[u8], frame: &Frame<'_>| {
        let cap = best.as_ref().map_or(data.len(), Vec::len);
        // No packing operation removes anything outside the DHT segments.
        let removable = frame
            .tables
            .iter()
            .map(|(range, _)| range.len())
            .sum::<usize>();
        if file.len().saturating_sub(removable) < cap
            && let Ok(compact) = compact_tables(file, frame)
            && compact.len() < cap
        {
            best = Some(compact);
        }
    };
    consider(data, &before);
    let supported = smallpeg::visit_jpeg_candidates_with(data, &limits, |file| {
        if let Ok(frame) = inspect(&file) {
            consider(&file, &frame);
        }
    });
    let Some(candidate) = best.filter(|_| supported.is_some()) else {
        return Ok(data.to_vec());
    };
    verified_maximum(data, &before, candidate, &limits)
}

fn verified_maximum(
    data: &[u8],
    before: &Frame<'_>,
    candidate: Vec<u8>,
    limits: &smallpeg::Limits,
) -> Result<Vec<u8>, String> {
    if verify(data, before, &candidate, limits).is_ok() {
        Ok(candidate)
    } else {
        drop(candidate);
        independent_maximum(data)
    }
}

fn independent_maximum(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut best = optimize(data, true)?;
    if let Ok(candidate) = encode(data, smallpeg::optimize_jpeg_maximum_with)
        && candidate.len() < best.len()
    {
        best = candidate;
    }
    // Price the extra plan on its final compacted, independently verified file.
    // The existing Maximum result wins ties, skips and validation failures.
    if let Ok(candidate) = encode(data, smallpeg::optimize_jpeg_extra_with)
        && candidate.len() < best.len()
    {
        best = candidate;
    }
    Ok(best)
}

fn encode(
    data: &[u8],
    optimizer: fn(&[u8], &smallpeg::Limits) -> Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let before = inspect(data)?;
    let Some(limits) = limits_for(data, &before)? else {
        return Ok(data.to_vec());
    };
    let Some(proposed) = optimizer(data, &limits) else {
        return Ok(data.to_vec());
    };
    let mut candidate = compact_tables(data, &before)?;
    let alternative = compact_tables(&proposed, &inspect(&proposed)?)?;
    if alternative.len() < candidate.len() {
        candidate = alternative;
    }
    if candidate.len() >= data.len() {
        return Ok(data.to_vec());
    }
    verify(data, &before, &candidate, &limits)?;
    Ok(candidate)
}

fn verify(
    data: &[u8],
    before: &Frame<'_>,
    candidate: &[u8],
    limits: &smallpeg::Limits,
) -> Result<(), String> {
    let after = inspect(candidate)?;
    if before.metadata != after.metadata
        || before.quantization != after.quantization
        || before.layout != after.layout
    {
        return Err("JPEG metadata or quantization verification failed".into());
    }
    // The emitter works on unmodified quantized DCT coefficients. Verify its
    // output as pixels with a separate decoder compiled in portable, safe Rust.
    if !smallpeg::same_coefficients(data, candidate, limits) {
        return Err("JPEG quantized coefficients changed".into());
    }
    if decode(data)? != decode(candidate)? {
        return Err("JPEG pixels changed".into());
    }
    Ok(())
}

pub(crate) fn optimize_lossy(data: &[u8], thorough: bool) -> Result<Option<Vec<u8>>, String> {
    let before = inspect(data)?;
    if before.keep_original {
        return Ok(None);
    }
    let Some(info) = smallpeg::jpeg_info(data) else {
        return Ok(None);
    };
    if !matches!(info.components, 1 | 3)
        || u64::from(info.width) * u64::from(info.height) > MAX_PIXELS as u64
    {
        return Ok(None);
    }
    let limits = smallpeg::Limits::default()
        .max_pixels(MAX_PIXELS as u64)
        .max_scans(96);
    let Some(proposed) = smallpeg::requantize_jpeg_with(data, &limits, thorough) else {
        return Ok(None);
    };
    let encoded = inspect(&proposed)?;
    if before.metadata != encoded.metadata || before.layout != encoded.layout {
        return Ok(None);
    }
    let compact = compact_tables(&proposed, &encoded)?;
    if compact.len() >= data.len() {
        return Ok(None);
    }
    let a = decode(data)?;
    let b = decode(&compact)?;
    if !super::quality::close(&a, &b, info.width as usize, usize::from(info.components)) {
        return Ok(None);
    }
    Ok(Some(compact))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn striped_jpeg() -> Vec<u8> {
        include_bytes!("../tests/fixtures/striped.jpg").to_vec()
    }

    #[test]
    fn huffman_tables_repacked_and_comment_retained() {
        let image = striped_jpeg();
        let first = inspect(&image).unwrap().tables[0].0.clone();
        let mut input = image[..first.start].to_vec();
        input.extend_from_slice(b"\xff\xfe\x00\x09comment");
        for _ in 0..8 {
            input.extend_from_slice(&image[first.clone()]);
        }
        input.extend_from_slice(&image[first.start..]);
        let result = optimize(&input, true).unwrap();
        assert!(result.len() < input.len());
        assert_eq!(decode(&result).unwrap(), decode(&input).unwrap());
        assert_eq!(
            inspect(&result).unwrap().metadata,
            inspect(&input).unwrap().metadata
        );
    }
    #[test]
    fn progressive_partition_preserves_color_coefficients_and_samples() {
        let source = include_bytes!("../tests/fixtures/progressive-search.jpg");
        let deep = optimize(source, true).unwrap();
        let fast = optimize(source, false).unwrap();
        assert!(deep.len() < fast.len());
        assert!(smallpeg::same_coefficients(
            source,
            &deep,
            &smallpeg::Limits::default()
        ));
        assert_eq!(decode(source).unwrap(), decode(&deep).unwrap());
        let maximum = optimize_maximum(source).unwrap();
        assert!(maximum.len() <= deep.len());
        assert!(smallpeg::same_coefficients(
            source,
            &maximum,
            &smallpeg::Limits::default()
        ));
        assert_eq!(decode(source).unwrap(), decode(&maximum).unwrap());
    }

    #[test]
    fn extra_scan_plan_preserves_markers_and_rejects_modified_metadata() {
        let jpeg = include_bytes!("../tests/fixtures/progressive-search.jpg");
        let mut source = jpeg[..2].to_vec();
        // An EOI inside a length-delimited comment must not end the image.
        source.extend_from_slice(b"\xff\xfe\x00\x0dextra-com\xff\xd9");
        source.extend_from_slice(&jpeg[2..jpeg.len() - 2]);
        source.extend_from_slice(b"\xff\xfe\x00\x06tail\xff\xd9");
        let verified = encode(&source, smallpeg::optimize_jpeg_extra_with).unwrap();
        assert!(verified.len() < source.len());
        let before = inspect(&source).unwrap();
        let after = inspect(&verified).unwrap();
        assert_eq!(before.metadata, after.metadata);
        assert_eq!(before.quantization, after.quantization);
        assert_eq!(before.layout, after.layout);
        assert!(smallpeg::same_coefficients(
            &source,
            &verified,
            &smallpeg::Limits::default()
        ));
        assert_eq!(decode(&source).unwrap(), decode(&verified).unwrap());

        let corrupted = encode(&source, |input, limits| {
            let mut out = smallpeg::optimize_jpeg_extra_with(input, limits)?;
            let index = out.windows(9).position(|w| w == b"extra-com")?;
            out[index] ^= 1;
            Some(out)
        });
        assert!(corrupted.unwrap_err().contains("metadata"));
        source.extend_from_slice(b"attached second object");
        assert_eq!(optimize_maximum(&source).unwrap(), source);
    }

    #[test]
    fn combined_search_includes_all_historical_candidates_and_checks_mixed_scans() {
        let limits = smallpeg::Limits::default().max_scans(96);
        for src in [
            include_bytes!("../tests/fixtures/progressive-search.jpg").as_slice(),
            include_bytes!("../tests/fixtures/requantize.jpg").as_slice(),
            include_bytes!("../tests/fixtures/striped.jpg").as_slice(),
        ] {
            let frame = inspect(src).unwrap();
            let mut candidates = Vec::new();
            smallpeg::visit_jpeg_candidates_with(src, &limits, |f| candidates.push(f)).unwrap();
            for candidate in &candidates {
                let compact = compact_tables(candidate, &inspect(candidate).unwrap()).unwrap();
                verify(src, &frame, &compact, &limits).unwrap();
            }
            for f in [
                smallpeg::optimize_jpeg_baseline_with,
                smallpeg::optimize_jpeg_with,
                smallpeg::optimize_jpeg_maximum_with,
                smallpeg::optimize_jpeg_extra_with,
            ] {
                if let Some(old) = f(src, &limits) {
                    assert!(candidates.contains(&old));
                }
            }
            assert!(
                optimize_maximum(src).unwrap().len() <= independent_maximum(src).unwrap().len()
            );
        }
    }

    #[test]
    fn hybrid_round_trips_odd_dimensions_and_corruption_retries_independent_plans() {
        let limits = smallpeg::Limits::default().max_scans(96);
        let mut source = include_bytes!("../tests/fixtures/progressive-search.jpg").to_vec();
        // Trim one displayed row and column while keeping the full MCU grid.
        let sof = source.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        source[sof + 6] -= 1;
        source[sof + 8] -= 1;
        let before = inspect(&source).unwrap();
        let mut candidates = Vec::new();
        smallpeg::visit_jpeg_candidates_with(&source, &limits, |f| candidates.push(f)).unwrap();
        // Sequential + 2 ordinary + 3 sampled + 1 mixed progressive script.
        assert_eq!(candidates.len(), 7);
        let mut hybrid = candidates.pop().unwrap();
        verify(&source, &before, &hybrid, &limits).unwrap();
        let again = optimize_maximum(&hybrid).unwrap();
        assert!(again.len() <= hybrid.len());
        verify(&source, &before, &again, &limits).unwrap();

        hybrid.splice(2..2, [0xff, 0xfe, 0x00, 0x03, b'!']);
        assert!(verify(&source, &before, &hybrid, &limits).is_err());
        let retried = verified_maximum(&source, &before, hybrid, &limits).unwrap();
        assert_eq!(retried, independent_maximum(&source).unwrap());
        verify(&source, &before, &retried, &limits).unwrap();
    }

    #[test]
    fn combined_search_retains_protected_files_and_no_results_on_invalid_input() {
        let source = striped_jpeg();
        let mut protected = source[..2].to_vec();
        protected.extend_from_slice(b"\xff\xed\x00\x10Photoshop 3.0\0");
        protected.extend_from_slice(&source[2..]);
        assert_eq!(optimize_maximum(&protected).unwrap(), protected);
        let limits = smallpeg::Limits::default().max_pixels(1);
        assert!(smallpeg::visit_jpeg_candidates_with(&source, &limits, |_| panic!()).is_none());
        let truncated = &source[..source.len() / 2];
        assert!(
            smallpeg::visit_jpeg_candidates_with(
                truncated,
                &smallpeg::Limits::default(),
                |_| panic!()
            )
            .is_none()
        );
    }

    #[test]
    fn pictures_with_attachments_are_ignored() {
        let mut image = striped_jpeg();
        image.extend_from_slice(b"attached second object");
        assert_eq!(optimize(&image, true).unwrap(), image);
        let image = striped_jpeg();
        let mut private = image[..2].to_vec();
        private.extend_from_slice(b"\xff\xe2\x00\x06MPF\0");
        private.extend(&image[2..]);
        assert_eq!(optimize(&private, true).unwrap(), private);
        let mut signed = image[..2].to_vec();
        signed.extend_from_slice(b"\xff\xeb\x00\x06JUMB");
        signed.extend(&image[2..]);
        assert_eq!(optimize(&signed, true).unwrap(), signed);
    }

    #[test]
    fn noncanonical_component_layouts_remain_byte_identical() {
        let gray = striped_jpeg();
        let color = include_bytes!("../tests/fixtures/progressive-search.jpg");
        for (src, count) in [(gray.as_slice(), 1), (color.as_slice(), 3)] {
            // Both fixtures have one interleaved or grayscale sequential scan.
            let sof = src.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
            let sos = src.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
            let mut zero_based = src.to_vec();
            for id in 0..count {
                zero_based[sof + 10 + id * 3] = id as u8;
                zero_based[sos + 5 + id * 2] = id as u8;
            }
            assert_eq!(optimize_maximum(&zero_based).unwrap(), zero_based);
            assert!(optimize_lossy(&zero_based, true).unwrap().is_none());
            if count == 1 {
                let mut other_sampling = src.to_vec();
                other_sampling[sof + 11] = 0x22;
                assert_eq!(optimize_maximum(&other_sampling).unwrap(), other_sampling);
            }
        }
    }

    #[test]
    fn lossy_requantization_keeps_markers_and_is_idempotent() {
        let jpeg = include_bytes!("../tests/fixtures/requantize.jpg");
        let mut source = jpeg[..2].to_vec();
        source.extend_from_slice(b"\xff\xfe\x00\x09comment");
        source.extend_from_slice(&jpeg[2..]);
        let candidate = optimize_lossy(&source, true).unwrap().unwrap();
        assert!(candidate.len() < source.len());
        assert_eq!(
            inspect(&source).unwrap().metadata,
            inspect(&candidate).unwrap().metadata
        );
        let a = decode(&source).unwrap();
        let b = decode(&candidate).unwrap();
        assert_ne!(a, b);
        assert!(super::super::quality::close(&a, &b, 96, 3));
        assert!(optimize_lossy(&candidate, true).unwrap().is_none());
        assert!(smallpeg::same_coefficients(
            &source,
            &optimize(&source, true).unwrap(),
            &smallpeg::Limits::default()
        ));
        source.extend_from_slice(b"opaque companion data");
        assert!(optimize_lossy(&source, false).unwrap().is_none());
    }
}
