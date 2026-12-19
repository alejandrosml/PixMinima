#![forbid(unsafe_code)]
//! Probe for tests only. Read one tiny, deinterlaced raster in the parity.py format.
use lastpng::{BitDepth, ColorType, Encoder, EncoderOptions, Level, PixelFormat, PixelLayout};
use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut buffer = Vec::new();
    const MAX_INPUT: usize = 2 << 20;
    io::stdin()
        .take((MAX_INPUT + 1) as u64)
        .read_to_end(&mut buffer)?;
    if !(18..=MAX_INPUT).contains(&buffer.len()) {
        return Err("invalid size".into());
    }
    let level = match buffer[0] {
        1 => Level::Ultrafast,
        5 => Level::Extra,
        6 => Level::MaxEffort,
        _ => return Err("expected effort 1, 5 or 6".into()),
    };
    let width = u32::from_be_bytes(buffer[1..5].try_into()?);
    let height = u32::from_be_bytes(buffer[5..9].try_into()?);
    if !(1..=4096).contains(&width)
        || !(1..=4096).contains(&height)
        || u64::from(width) * u64::from(height) > 1024 * 1024
        || buffer[11..14] != [0, 0, 0]
    {
        return Err("unsupported image".into());
    }
    let depth = BitDepth::from_u8(buffer[9]).ok_or("invalid depth")?;
    let color = ColorType::from_u8(buffer[10]).ok_or("invalid color")?;
    let plte = usize::from(u16::from_be_bytes(buffer[14..16].try_into()?));
    let trns = usize::from(u16::from_be_bytes(buffer[16..18].try_into()?));
    let mut format = PixelFormat::new(color, depth, PixelLayout::Packed);
    if plte != 0 {
        format.palette = Some(buffer.get(18..18 + plte).ok_or("missing palette")?);
    }
    if trns != 0 {
        format.transparency = Some(
            buffer
                .get(18 + plte..18 + plte + trns)
                .ok_or("missing tRNS")?,
        );
    }
    let pixels = buffer.get(18 + plte + trns..).ok_or("missing pixels")?;
    let options = EncoderOptions::exact(level);
    let encoder = Encoder::from_buffer(width, height, format, pixels, options)?;
    encoder.write_png(io::stdout().lock())?;
    Ok(())
}
