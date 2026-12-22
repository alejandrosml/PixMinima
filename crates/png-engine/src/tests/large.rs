use super::*;

// A 5461-pixel RGB8 line including its filter byte occupies exactly 16 KiB.
// Header checks must not allocate a raster or depend on the zlib payload.
#[test]
fn repacking_has_separate_bounds_only_for_still_rgb8_and_rgba8() {
    let candidate =
        |h, depth, color, interlace| png(&header(5461, h, depth, color, interlace), &[], &[0]);
    let at = candidate(8192, 8, 2, 0);
    assert!(Image::parse(&at).is_ok());
    assert!(Image::large_still(&at).unwrap().is_none());
    for rows in [8193, 12288] {
        let file = candidate(rows, 8, 2, 0);
        assert!(Image::parse(&file).is_err());
        let (_, stride) = Image::large_still(&file).unwrap().unwrap();
        assert_eq!(stride, 16384);
    }
    let rgba = candidate(8192, 8, 6, 0);
    assert!(Image::large_still(&rgba).unwrap().is_some());
    let oversized = candidate(12289, 8, 2, 0);
    assert!(matches!(
        Image::large_still(&oversized),
        Err(message) if message.contains("192 MiB")
    ));
    assert!(Image::parse(&oversized).is_err());
    for file in [
        candidate(8193, 8, 2, 1),
        candidate(5000, 16, 2, 0),
        candidate(31000, 8, 0, 0),
        candidate(31000, 8, 3, 0),
        candidate(u32::MAX, 8, 2, 0),
    ] {
        assert!(Image::large_still(&file).unwrap().is_none());
        assert!(Image::parse(&file).is_err());
    }
}

#[test]
fn repacking_validates_crc_and_keeps_one_frame_animations_out() {
    let ihdr = header(5461, 8193, 8, 2, 0);
    let mut broken = png(&ihdr, &[], &[0]);
    broken[29] ^= 1;
    assert!(Image::large_still(&broken).is_err());
    let control = (1u64 << 32).to_be_bytes().to_vec();
    let animation = png(
        &ihdr,
        &[
            (*b"acTL", control),
            (*b"fcTL", framectl(0, 5461, 8193, 0, 0)),
        ],
        &[0],
    );
    assert!(Image::large_still(&animation).is_err());
    assert!(Image::parse(&animation).is_err());
}

#[test]
fn idat_only_repacking_preserves_filtered_bytes_and_ancillary_chunks() {
    // Exercise the same encoder on small, independently decodable inputs.
    for (color, channels) in [(2, 3), (6, 4)] {
        let ihdr = header(39, 21, 8, color, 0);
        let stride = 39 * channels + 1;
        let mut raw = vec![0; stride * 21];
        for (i, row) in raw.chunks_mut(stride).enumerate() {
            row[0] = (i % 5) as u8;
            row[1] = i as u8;
        }
        let text = b"Comment\0original".to_vec();
        let file = png(
            &ihdr,
            &[(*b"tEXt", text.clone()), (*b"vpAg", vec![42])],
            &raw,
        );
        let repack = |input: &[u8]| {
            let image = Image::parse(input)?;
            crate::large::repack(input, &image, stride, &trials::SERIAL)
        };
        let output = repack(&file).unwrap();
        assert!(output.len() < file.len());
        let result = Image::parse(&output).unwrap();
        assert_eq!(result.chunks[1].data, text);
        assert_eq!(result.chunks[2].data, [42]);
        assert_eq!(
            inflate(&result.compressed(&result.streams[0]), raw.len()).unwrap(),
            raw
        );
        assert_eq!(parse_samples(&file), parse_samples(&output));
        assert_eq!(repack(&output).unwrap(), output);
        let sensitive = png(&ihdr, &[(*b"vpAG", vec![42])], &raw);
        assert_eq!(repack(&sensitive).unwrap(), sensitive);
        raw[stride * 20] = 5;
        assert!(repack(&png(&ihdr, &[], &raw)).is_err());
        assert!(repack(&png(&ihdr, &[], &raw[..raw.len() - 1])).is_err());
        raw.push(0);
        assert!(repack(&png(&ihdr, &[], &raw)).is_err());
    }
}
