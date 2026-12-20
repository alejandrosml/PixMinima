//! Replay the vendored scalar encoder on one validated TIFF strip.
#![forbid(unsafe_code)]
use lastpng_deflate::{Level, Options, compress};
use std::io::{self, Read, Write};

fn main() -> io::Result<()> {
    let mut strip = Vec::new();
    io::stdin().take(1 << 20).read_to_end(&mut strip)?;
    assert!((6144..1 << 20).contains(&strip.len()));
    let result = compress(&strip, Level::Extra, Options::default());
    io::stdout().write_all(&result)
}
