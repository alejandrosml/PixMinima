//! One optional, bounded scalar LastPNG trial after Maximum's regular search.
//! Work from the original raster: reducing to grayscale first can rule out
//! profitable palette arrangements. Only borrow a verified ICC from the winner.
use crate::{
    filters::Samples,
    format::{Image, MAGIC, write_chunk},
    inflate, reduce,
};
use ::lastpng::{BitDepth, ColorType, Encoder, EncoderOptions, Level, PixelFormat, PixelLayout};
use std::collections::HashSet;

const MAX_FILE: usize = 2 << 20;
const MAX_RASTER: usize = 1 << 20;
const MAX_ICC: usize = 64 << 10;
const MAX_SIDE: usize = 4096;

pub(super) fn improve(input: &[u8], best: &[u8]) -> Option<Vec<u8>> {
    // All state is local and both inputs stay immutable on error or unwind.
    // The size gates are needed separately: a global allocation failure can abort.
    std::panic::catch_unwind(|| candidate(input, best))
        .ok()
        .flatten()
}

fn eligible(source: &Image<'_>) -> bool {
    let h = source.header;
    if source.preserve_entire_file
        || source.streams.len() != 1
        || h.interlaced
        || h.depth != 8
        || !matches!(h.color, 2 | 6)
        || !(8..=MAX_SIDE).contains(&h.width)
        || !(8..=MAX_SIDE).contains(&h.height)
        || h.width * h.height < 4096
        || h.width * h.height * h.channels() > MAX_RASTER
        || source.chunks.len() > 4096
    {
        return false;
    }
    // A one-frame APNG can have exactly one stream. Exclude its control
    // chunks, private extensions, sBIT, suggested palettes and keyed input.
    // Color-space records must precede any newly inserted palette.
    let mut before_tables = true;
    source.chunks.iter().all(|c| match &c.kind {
        b"IHDR" | b"IEND" | b"pHYs" | b"tIME" | b"iTXt" | b"tEXt" | b"zTXt" => true,
        b"gAMA" | b"sRGB" | b"cHRM" | b"iCCP" => before_tables,
        b"IDAT" | b"bKGD" => {
            before_tables = false;
            true
        }
        _ => false,
    })
}

fn choose(samples: &Samples, limit: usize) -> Option<Level> {
    // Count exact tuples including RGB under zero alpha. Stop as soon as the
    // raster cannot use a palette. No palette ordering depends on the hash seed.
    let mut colors = HashSet::new();
    colors.try_reserve(257).ok()?;
    let mut previous = None;
    for pixel in samples.bytes.chunks_exact(samples.header.channels()) {
        if previous == Some(pixel) {
            continue;
        }
        previous = Some(pixel);
        colors.insert(pixel);
        if colors.len() > 256 {
            // Extra is the lower-cost photo probe. Skip high-color RGBA and
            // already compact RGB rasters rather than trying both levels.
            return (samples.header.color == 2 && limit >= samples.bytes.len() / 8)
                .then_some(Level::Extra);
        }
    }
    (colors.len() >= 2).then_some(Level::MaxEffort)
}

fn decode(image: &Image<'_>) -> Option<Samples> {
    let [stream] = image.streams.as_slice() else {
        return None;
    };
    let size = stream.header.passes().ok()?.1;
    if size > MAX_RASTER + MAX_SIDE {
        return None;
    }
    let raw = inflate(&image.compressed(stream), size).ok()?;
    Samples::decode(stream.header, &raw, image.palette).ok()
}

fn chunk<'a>(image: &Image<'a>, kind: &[u8; 4]) -> Option<&'a [u8]> {
    image
        .chunks
        .iter()
        .find(|c| c.kind == *kind)
        .map(|c| c.data)
}

// The regular Maximum pass can already have recompressed this profile. Avoid
// running its search again, and never trust a different compressed payload
// without checking the identifier, method, exact stream length and raw bytes.
fn smaller_icc<'a>(source: &Image<'_>, best: &'a [u8]) -> Option<&'a [u8]> {
    let old = chunk(source, b"iCCP")?;
    if old.len() > MAX_ICC {
        return None;
    }
    let winner = Image::parse(best).ok()?;
    if winner.header != source.header {
        return None;
    }
    let new = chunk(&winner, b"iCCP")?;
    let n = old.iter().position(|&b| b == 0)?;
    if new.len() >= old.len()
        || !(1..=79).contains(&n)
        || old.get(n + 1) != Some(&0)
        || new.get(..n + 2)? != &old[..n + 2]
    {
        return None;
    }
    let original = &old[n + 2..];
    let decoded =
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(original, MAX_ICC).ok()?;
    (inflate(original, decoded.len()).ok()? == decoded
        && inflate(&new[n + 2..], decoded.len()).ok()? == decoded)
        .then_some(new)
}

fn encode(samples: &Samples, level: Level, icc: bool, limit: usize) -> Option<Vec<u8>> {
    let h = samples.header;
    let format = PixelFormat::new(
        ColorType::from_u8(h.color)?,
        BitDepth::Eight,
        PixelLayout::Packed,
    );
    let mut options = EncoderOptions::exact(level);
    options.preserve_color_space = icc;
    let encoder = Encoder::from_buffer(
        h.width as u32,
        h.height as u32,
        format,
        &samples.bytes,
        options,
    )
    .ok()?;
    // The bare PNG already has to beat the incumbent, even before metadata.
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(limit).ok()?;
    bytes.resize(limit, 0);
    let mut remaining = bytes.as_mut_slice();
    encoder.write_png(&mut remaining).ok()?;
    let written = limit - remaining.len();
    bytes.truncate(written);
    Some(bytes)
}

// The only accepted source layouts are RGB8 and RGBA8. A suggested background
// must survive exactly, even when it never occurs among the image pixels.
fn background(rgb: &[u8], target: &Image<'_>) -> Option<Vec<u8>> {
    let [0, r, 0, g, 0, b] = *rgb else {
        return None;
    };
    let h = target.header;
    match h.color {
        2 | 6 if h.depth == 8 => Some(rgb.to_vec()),
        3 => {
            let index = chunk(target, b"PLTE")?
                .as_chunks::<3>()
                .0
                .iter()
                .position(|&v| v == [r, g, b])?;
            Some(vec![u8::try_from(index).ok()?])
        }
        0 | 4 if r == g && g == b => {
            let scaled = u32::from(r) * ((1u32 << h.depth) - 1);
            scaled
                .is_multiple_of(255)
                .then(|| ((scaled / 255) as u16).to_be_bytes().to_vec())
        }
        _ => None,
    }
}

fn rebuild(
    source: &Image<'_>,
    bare: &Image<'_>,
    profile: Option<&[u8]>,
    limit: usize,
) -> Option<Vec<u8>> {
    let h = bare.header;
    if h.width != source.header.width
        || h.height != source.header.height
        || h.interlaced
        || h.depth > 8
        || (chunk(source, b"iCCP").is_some() && h != source.header)
        || (bare.palette.is_some() && h.color != 3)
        || !bare
            .chunks
            .iter()
            .all(|c| matches!(&c.kind, b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND"))
    {
        return None;
    }
    let mut out = Vec::new();
    out.try_reserve_exact(limit).ok()?;
    out.extend_from_slice(MAGIC);
    let mut append = |kind: &[u8; 4], bytes: &[u8]| {
        if out.len() + 12 + bytes.len() > limit {
            return None;
        }
        write_chunk(&mut out, kind, &[], bytes);
        Some(())
    };
    // Preserve all source metadata in its original relative order, including
    // text after IDAT. An indexed bKGD must follow the generated PLTE.
    let mut tables = false;
    let mut data = false;
    for c in &source.chunks {
        if !tables && matches!(&c.kind, b"bKGD" | b"IDAT") {
            for table in &bare.chunks {
                if matches!(&table.kind, b"PLTE" | b"tRNS") {
                    append(&table.kind, table.data)?;
                }
            }
            tables = true;
        }
        match &c.kind {
            b"IHDR" => append(&c.kind, bare.chunks[0].data)?,
            b"iCCP" => append(&c.kind, profile.unwrap_or(c.data))?,
            b"bKGD" => append(&c.kind, &background(c.data, bare)?)?,
            b"IDAT" => {
                if !data {
                    for &index in &bare.streams[0].chunks {
                        append(&c.kind, bare.chunks[index].data)?;
                    }
                    data = true;
                }
            }
            _ => append(&c.kind, c.data)?,
        }
    }
    Some(out)
}

fn candidate(input: &[u8], best: &[u8]) -> Option<Vec<u8>> {
    if input.len() > MAX_FILE || best.len() > input.len() || best.len() <= 64 {
        return None;
    }
    let source = Image::parse(input).ok()?;
    if !eligible(&source) {
        return None;
    }
    let original = decode(&source)?;
    let limit = best.len() - 1;
    let level = choose(&original, limit)?;
    let encoded = encode(&original, level, chunk(&source, b"iCCP").is_some(), limit)?;
    let bare = Image::parse(&encoded).ok()?;
    let file = rebuild(&source, &bare, smaller_icc(&source, best), limit)?;
    let actual = Image::parse(&file).ok()?;
    let verified = decode(&actual)?;
    reduce::same_pixels(&source, &original, &actual, &verified).then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec_zlib;

    fn png(color: u8, depth: u8, metadata: &[(&[u8; 4], &[u8])], raw: &[u8]) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        let header = [0, 0, 0, 64, 0, 0, 0, 64, depth, color, 0, 0, 0];
        write_chunk(&mut bytes, b"IHDR", &[], &header);
        for (kind, body) in metadata {
            write_chunk(&mut bytes, kind, &[], body);
        }
        let zlib = compress_to_vec_zlib(raw, 0);
        for part in zlib.chunks(512) {
            write_chunk(&mut bytes, b"IDAT", &[], part);
        }
        write_chunk(&mut bytes, b"IEND", &[], &[]);
        bytes
    }

    fn raster(channels: usize, colors: usize) -> Vec<u8> {
        let mut raw = Vec::new();
        for index in 0..4096 {
            if index % 64 == 0 {
                raw.push(0);
            }
            let n = index % colors;
            // Deliberately vary RGB at alpha zero, including the 257th color.
            raw.extend_from_slice(&[n as u8, (n >> 8) as u8, 77, 0][..channels]);
        }
        raw
    }

    #[test]
    fn one_effort_depends_on_actual_color_count_and_incumbent() {
        let pick = |color, n, budget| {
            let input = png(color, 8, &[], &raster(if color == 2 { 3 } else { 4 }, n));
            let samples = decode(&Image::parse(&input).unwrap()).unwrap();
            choose(&samples, budget)
        };
        assert!(pick(2, 1, 2000).is_none());
        assert!(matches!(pick(2, 2, 128), Some(Level::MaxEffort)));
        assert!(matches!(pick(6, 256, 2000), Some(Level::MaxEffort)));
        assert!(pick(6, 257, 2000).is_none());
        assert!(matches!(pick(2, 257, 2000), Some(Level::Extra)));
        assert!(pick(2, 257, 1000).is_none());
    }

    #[test]
    fn exact_output_includes_invisible_rgb_and_never_replaces_a_tie() {
        let input = png(6, 8, &[(b"tEXt", b"key\0hidden")], &raster(4, 17));
        let result = improve(&input, &input).unwrap();
        assert!(result.len() < input.len());
        let source = Image::parse(&input).unwrap();
        let actual = Image::parse(&result).unwrap();
        assert_eq!(chunk(&actual, b"tEXt"), Some(&b"key\0hidden"[..]));
        let mut original = decode(&source).unwrap();
        let verified = decode(&actual).unwrap();
        assert!(reduce::same_pixels(&source, &original, &actual, &verified));
        original.bytes[0] ^= 1;
        assert!(!reduce::same_pixels(&source, &original, &actual, &verified));
        assert!(improve(&input, &result).is_none());
        assert!(improve(&input, &[0; 65]).is_none());
    }

    #[test]
    fn palette_preserves_background_location_and_rejects_missing_colors() {
        let mut original = png(
            2,
            8,
            &[
                (b"sRGB", &[0]),
                (b"bKGD", &[0, 255, 0, 255, 0, 255]),
                (b"pHYs", &[0; 9]),
            ],
            &[&[0][..], &[0, 0, 0, 255, 255, 255].repeat(32)]
                .concat()
                .repeat(64),
        );
        original.truncate(original.len() - 12);
        write_chunk(&mut original, b"tEXt", &[], b"keys\0after");
        write_chunk(&mut original, b"IEND", &[], &[]);
        let source = Image::parse(&original).unwrap();
        let packed = [0, 85, 85, 85, 85, 85, 85, 85, 85].repeat(64);
        let idat = png(3, 1, &[(b"PLTE", &[0, 0, 0, 255, 255, 255])], &packed);
        let target = Image::parse(&idat).unwrap();
        let output = rebuild(&source, &target, None, original.len()).unwrap();
        let actual = Image::parse(&output).unwrap();
        assert_eq!(actual.chunks[1].kind, *b"sRGB");
        assert_eq!(actual.chunks[2].kind, *b"PLTE");
        assert_eq!(actual.chunks[3].kind, *b"bKGD");
        assert_eq!(actual.chunks[3].data, &[1]);
        assert_eq!(actual.chunks[4].kind, *b"pHYs");
        assert_eq!(actual.chunks[actual.chunks.len() - 2].kind, *b"tEXt");
        assert!(reduce::same_pixels(
            &source,
            &decode(&source).unwrap(),
            &actual,
            &decode(&actual).unwrap()
        ));
        assert!(background(&[0, 17, 0, 17, 0, 17], &target).is_none());
        let gray = png(0, 1, &[], &packed);
        let gray = Image::parse(&gray).unwrap();
        assert_eq!(
            background(&[0, 255, 0, 255, 0, 255], &gray).unwrap(),
            [0, 1]
        );
        assert!(background(&[0, 127, 0, 127, 0, 127], &gray).is_none());
        assert!(background(&[0, 255, 0, 0, 0, 0], &gray).is_none());
    }

    #[test]
    fn borrows_only_equivalent_fully_consumed_icc_streams() {
        let mut body = vec![0; 2048];
        body[..4].copy_from_slice(&2048u32.to_be_bytes());
        body[16..20].copy_from_slice(b"RGB ");
        body[36..40].copy_from_slice(b"acsp");
        body[128..132].copy_from_slice(&1u32.to_be_bytes());
        body[132..136].copy_from_slice(b"wtpt");
        body[136..140].copy_from_slice(&144u32.to_be_bytes());
        body[140..144].copy_from_slice(&20u32.to_be_bytes());
        body[144..148].copy_from_slice(b"XYZ ");
        let mut old = b"RGB\0\0".to_vec();
        old.extend(compress_to_vec_zlib(&body, 0));
        let raw = raster(3, 300);
        let fixture = |icc: &[u8]| png(2, 8, &[(b"iCCP", icc)], &raw);
        let input = fixture(&old);
        let source = Image::parse(&input).unwrap();
        let optimized = crate::icc::candidate(&source).unwrap();
        let winner = fixture(&optimized);
        let result = improve(&input, &winner).unwrap();
        let actual = Image::parse(&result).unwrap();
        assert_eq!(actual.header, source.header);
        assert_eq!(chunk(&actual, b"iCCP"), Some(optimized.as_slice()));
        let mut different_name = optimized.clone();
        different_name[0] = b'X';
        assert!(smaller_icc(&source, &fixture(&different_name)).is_none());
        let mut suffix = optimized;
        suffix.push(0);
        assert!(smaller_icc(&source, &fixture(&suffix)).is_none());
        body[300] ^= 1;
        let mut different = b"RGB\0\0".to_vec();
        different.extend(compress_to_vec_zlib(&body, 9));
        assert!(smaller_icc(&source, &fixture(&different)).is_none());
    }

    #[test]
    fn rejects_one_frame_animation_protected_chunks_and_oversized_rasters() {
        let raw = raster(3, 17);
        let mut fc = [0; 26];
        fc[7] = 64;
        fc[11] = 64;
        let apng = png(
            2,
            8,
            &[(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]), (b"fcTL", &fc)],
            &raw,
        );
        let animation = Image::parse(&apng).unwrap();
        assert_eq!(animation.streams.len(), 1);
        assert!(!eligible(&animation));
        for (kind, data) in [
            (b"paNG", &b"signature"[..]),
            (b"vpAg", &[0; 9]),
            (b"sBIT", &[8; 3]),
            (b"tRNS", &[0; 6]),
            (b"PLTE", &[12, 31, 82]),
        ] {
            let input = png(2, 8, &[(kind, data)], &raw);
            assert!(!eligible(&Image::parse(&input).unwrap()));
            assert!(improve(&input, &input).is_none());
        }
        let normal = png(2, 8, &[], &raw);
        let mut image = Image::parse(&normal).unwrap();
        assert!(eligible(&image));
        image.header.interlaced = true;
        assert!(!eligible(&image));
        image.header.interlaced = false;
        image.header.width = 1024;
        image.header.height = 1024;
        assert!(!eligible(&image));
        assert!(improve(&normal[..normal.len() - 1], &[0; 90]).is_none());
    }
}
