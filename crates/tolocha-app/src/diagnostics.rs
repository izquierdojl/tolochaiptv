//! Diagnostics for development: a window snapshot written as a binary PPM image.

use std::io::Write;
use std::path::Path;

use slint::{Rgba8Pixel, SharedPixelBuffer};

pub fn write_ppm(path: &Path, buffer: &SharedPixelBuffer<Rgba8Pixel>) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(out, "P6\n{} {}\n255\n", buffer.width(), buffer.height())?;
    for pixel in buffer.as_slice() {
        out.write_all(&[pixel.r, pixel.g, pixel.b])?;
    }
    out.flush()
}
