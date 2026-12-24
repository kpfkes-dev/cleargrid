#![forbid(unsafe_code)]

//! Pure-Rust PNG snapshot writer for offscreen/vision agent verification.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use egui::ColorImage;

/// Encodes an `egui::ColorImage` as an 8-bit RGBA PNG file.
pub fn save_color_image_png(image: &ColorImage, path: &Path) -> Result<(), String> {
    let [w, h] = image.size;
    if w == 0 || h == 0 {
        return Err("empty image".to_owned());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?;
        }
    }
    let file = File::create(path).map_err(|e| format!("create png: {e}"))?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder
        .write_header()
        .map_err(|e| format!("png header: {e}"))?;

    let mut bytes = Vec::with_capacity(w * h * 4);
    for px in &image.pixels {
        bytes.push(px.r());
        bytes.push(px.g());
        bytes.push(px.b());
        bytes.push(px.a());
    }
    png_writer
        .write_image_data(&bytes)
        .map_err(|e| format!("png write: {e}"))
}
