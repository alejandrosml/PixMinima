//! Isolated, serial execution of the actual Maximum JPEG module.
//! The bench harness copies the production module and shared helpers verbatim.
#![forbid(unsafe_code)]
#![allow(dead_code)]

mod jpeg;
mod quality;
include!("shared.rs");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 3 {
        return Err("usage: jpeg-probe INPUT OUTPUT".into());
    }
    let input = std::fs::read(&args[1])?;
    let info = smallpeg::jpeg_info(&input).ok_or("JPEG header")?;
    let start = std::time::Instant::now();
    let result = jpeg::optimize_maximum(&input)?;
    let elapsed = start.elapsed().as_secs_f64();
    let mut file = std::fs::File::create_new(&args[2])?;
    std::io::Write::write_all(&mut file, &result)?;
    println!(
        "{} {} {} {} {elapsed:.6}",
        info.width,
        info.height,
        input.len(),
        result.len()
    );
    Ok(())
}
