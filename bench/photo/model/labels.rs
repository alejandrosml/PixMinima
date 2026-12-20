#![forbid(unsafe_code)]
#[path = "../../../crates/png-engine/src/photo_features.rs"]
mod features;
use lastpng_deflate::{Level, Options, compress};
use std::io::{self, Read};
use zenzop::Write;
fn main() -> io::Result<()> {
    let mut sc = features::Scratch::new();
    let mut input = io::stdin().lock();
    let mut buf = vec![0; 32768];
    let mut n = [0; 4];
    while input.read(&mut n[..1])? == 1 {
        input.read_exact(&mut n[1..])?;
        let size = u32::from_le_bytes(n) as usize;
        if !(3..=buf.len()).contains(&size) {
            return Err(io::Error::other("invalid band length"));
        }
        let bytes = &mut buf[..size];
        input.read_exact(bytes)?;
        let x = sc.features(bytes);
        let extra = compress(bytes, Level::Extra, Options::default());
        let mut options = zenzop::Options::default();
        options.enhanced = true;
        options.iteration_count = 4.try_into().unwrap();
        options.iterations_without_improvement = 3.try_into().unwrap();
        let mut z = zenzop::DeflateEncoder::new(options, Vec::new());
        z.write_all(bytes).unwrap();
        let zen = z.finish().unwrap().into_inner().len() + 6;
        let quick = miniz_oxide::deflate::compress_to_vec_zlib(bytes, 6).len();
        for f in x {
            print!("{f:.10},");
        }
        println!("{},{},{},{}", bytes.len(), extra.len(), zen, quick);
    }
    Ok(())
}
