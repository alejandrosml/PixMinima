//! Experimental lossless rewrapping for small, embedded PNG profiles only.
use super::{Image, compress_to_vec_zlib, compress_zlib_thorough, format::word, inflate};

const LIMIT: usize = 64 * 1024;

fn profile(data: &[u8], gray: bool) -> Option<Vec<u8>> {
    if data.len() > LIMIT {
        return None;
    }
    let n = data.iter().position(|&b| b == 0)?;
    let name = &data[..n];
    if !(1..=79).contains(&n)
        || data.get(n + 1) != Some(&0)
        || name.starts_with(b" ")
        || name.ends_with(b" ")
        || name.windows(2).any(|s| s == b"  ")
        || !name.iter().all(|&b| matches!(b, 32..=126 | 161..=255))
    {
        return None;
    }
    let (head, original) = data.split_at(n + 2);
    let decoded = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(original, LIMIT).ok()?;
    // Check exact input consumption as well as profile length and signature.
    if decoded.len() < 132
        || word(&decoded) != decoded.len()
        || &decoded[36..40] != b"acsp"
        || &decoded[16..20] != if gray { b"GRAY" } else { b"RGB " }
        || inflate(original, decoded.len()).ok()? != decoded
    {
        return None;
    }
    let count = word(&decoded[128..]);
    if count == 0 || count > (decoded.len() - 132) / 12 {
        return None;
    }
    let start = 132 + count * 12;
    for tag in decoded[132..start].as_chunks::<12>().0 {
        let offset = word(&tag[4..]);
        let len = word(&tag[8..]);
        if offset < start || len < 8 || offset.checked_add(len)? > decoded.len() {
            return None;
        }
    }
    let mut best = compress_to_vec_zlib(&decoded, 9);
    if let Ok(other) = compress_zlib_thorough(&decoded)
        && other.len() < best.len()
    {
        best = other;
    }
    if best.len() >= original.len() || inflate(&best, decoded.len()).ok()? != decoded {
        return None;
    }
    let mut result = head.to_vec();
    result.extend_from_slice(&best);
    Some(result)
}

pub(super) fn candidate(image: &Image<'_>) -> Option<Vec<u8>> {
    if image.preserve_entire_file {
        return None;
    }
    let mut result = None;
    for chunk in &image.chunks {
        match &chunk.kind {
            b"sRGB" => return None,
            b"PLTE" | b"IDAT" => break,
            b"iCCP" => result = Some(chunk.data),
            _ => {}
        }
    }
    profile(result?, matches!(image.header.color, 0 | 4))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{format::write_chunk, inflate, optimize_maximum_with_rows};

    fn fixture(size: usize) -> Vec<u8> {
        let mut data = vec![0; size];
        data[..4].copy_from_slice(&(size as u32).to_be_bytes());
        data[16..20].copy_from_slice(b"RGB ");
        data[36..40].copy_from_slice(b"acsp");
        data[128..132].copy_from_slice(&1u32.to_be_bytes());
        data[132..136].copy_from_slice(b"wtpt");
        data[136..140].copy_from_slice(&144u32.to_be_bytes());
        data[140..144].copy_from_slice(&20u32.to_be_bytes());
        data[144..148].copy_from_slice(b"XYZ ");
        data
    }

    fn chunk(body: &[u8]) -> Vec<u8> {
        let mut data = b"RGB Profile\0\0".to_vec();
        data.extend(compress_to_vec_zlib(body, 0));
        data
    }

    #[test]
    fn exact_profile_and_no_trailing_data_or_unbounded_inflation() {
        let body = fixture(2048);
        let mut data = chunk(&body);
        let small = profile(&data, false).unwrap();
        assert_eq!(&small[..13], b"RGB Profile\0\0");
        assert_eq!(inflate(&small[13..], body.len()).unwrap(), body);
        assert!(small.len() < data.len());
        assert_eq!(profile(&small, false), None);
        assert_eq!(profile(&data, true), None);
        data.push(0);
        assert_eq!(profile(&data, false), None);
        data.pop();
        data[12] = 1;
        assert_eq!(profile(&data, false), None);
        let mut malformed = body;
        malformed[136..140].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(profile(&chunk(&malformed), false), None);
        let mut large = b"RGB Profile\0\0".to_vec();
        large.extend(compress_to_vec_zlib(&fixture(LIMIT + 1), 9));
        assert_eq!(profile(&large, false), None);
    }

    #[test]
    fn maximum_preserves_profile_name_and_hidden_rgb_and_skips_signed_files() {
        let body = fixture(2048);
        let mut png = crate::format::MAGIC.to_vec();
        write_chunk(
            &mut png,
            b"IHDR",
            &[],
            &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0],
        );
        write_chunk(&mut png, b"iCCP", &[], &chunk(&body));
        let mut signed = png.clone();
        write_chunk(&mut signed, b"caBX", &[], b"signature");
        let raw = [0, 77, 65, 41, 0];
        for file in [&mut png, &mut signed] {
            write_chunk(file, b"IDAT", &[], &compress_to_vec_zlib(&raw, 0));
            write_chunk(file, b"IEND", &[], &[]);
        }
        let output = optimize_maximum_with_rows(&png, None).unwrap();
        let image = Image::parse(&output).unwrap();
        let icc = image.chunks[1].data;
        assert_eq!(image.chunks[1].kind, *b"iCCP");
        assert_eq!(&icc[..13], b"RGB Profile\0\0");
        assert_eq!(inflate(&icc[13..], body.len()).unwrap(), body);
        let zlib = image.compressed(&image.streams[0]);
        let scan = inflate(&zlib, raw.len()).unwrap();
        assert_eq!(
            super::super::Samples::decode(image.header, &scan, None)
                .unwrap()
                .bytes,
            &raw[1..]
        );
        assert!(output.len() < png.len());
        assert_eq!(optimize_maximum_with_rows(&signed, None).unwrap(), signed);
    }
}
