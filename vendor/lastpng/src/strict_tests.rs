use super::*;
#[test]
fn crc_vectors_cover_empty_and_split_input() {
    for (bytes, expected) in [
        (b"".as_slice(), 0),
        (b"IEND", 0xae42_6082),
        (b"123456789", 0xcbf4_3926),
    ] {
        for split in 0..=bytes.len() {
            let mut crc = scalar_crc::Hasher::new();
            crc.update(&bytes[..split]);
            crc.update(&bytes[split..]);
            assert_eq!(crc.finalize(), expected);
        }
    }
}

#[test]
fn exact_constructor_guards_hidden_samples_at_all_efforts() {
    let source = [39, 234, 18, 0, 149, 213, 67, 0, 117, 162, 34, 255];
    let format = PixelFormat::new(ColorType::Rgba, BitDepth::Eight, PixelLayout::Packed);
    for level in [
        Level::Ultrafast,
        Level::Fast,
        Level::Balance,
        Level::High,
        Level::Extra,
        Level::MaxEffort,
    ] {
        let options = EncoderOptions::exact(level);
        let mut bytes = vec![];
        Encoder::from_buffer(3, 1, format, &source, options)
            .unwrap()
            .write_png(&mut bytes)
            .unwrap();
        let mut decoder = test_png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(test_png::Transformations::EXPAND);
        let mut reader = decoder.read_info().unwrap();
        let mut decoded = [0; 12];
        reader.next_frame(&mut decoded).unwrap();
        assert_eq!(decoded, source, "{level:?}");
    }
}
