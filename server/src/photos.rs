//! Upload pipeline, matching src/lib/image.ts: accept JPEG/PNG/WebP by magic
//! bytes, apply EXIF orientation, shrink to ≤1200px wide, save as JPEG q82.

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::io::Cursor;

pub const MAX_WIDTH: u32 = 1200;
pub const JPEG_QUALITY: u8 = 82;

pub enum PhotoError {
    Unsupported,
    Processing(String),
}

pub fn process(bytes: &[u8]) -> Result<Vec<u8>, PhotoError> {
    let format = image::guess_format(bytes).map_err(|_| PhotoError::Unsupported)?;
    if !matches!(format, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) {
        return Err(PhotoError::Unsupported);
    }
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut decoder = reader.into_decoder().map_err(|e| PhotoError::Processing(e.to_string()))?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| PhotoError::Processing(e.to_string()))?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    if img.width() > MAX_WIDTH {
        let h = ((img.height() as u64 * MAX_WIDTH as u64) / img.width() as u64).max(1) as u32;
        img = img.resize_exact(MAX_WIDTH, h, image::imageops::FilterType::CatmullRom);
    }
    // JPEG has no alpha: flatten onto white like sharp does by default
    let rgb = if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let mut out = image::RgbImage::new(rgba.width(), rgba.height());
        for (o, p) in out.pixels_mut().zip(rgba.pixels()) {
            let a = p[3] as u16;
            for c in 0..3 {
                o[c] = ((p[c] as u16 * a + 255 * (255 - a)) / 255) as u8;
            }
        }
        out
    } else {
        img.into_rgb8()
    };
    let mut out = Vec::with_capacity(256 * 1024);
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(|e| PhotoError::Processing(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_images_and_resizes_large_pngs() {
        assert!(matches!(process(b"hello"), Err(PhotoError::Unsupported)));
        let big = DynamicImage::new_rgba8(2400, 600);
        let mut png = Vec::new();
        big.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let Ok(jpg) = process(&png) else { panic!("png should process") };
        let out = image::load_from_memory(&jpg).unwrap();
        assert_eq!((out.width(), out.height()), (1200, 300));
    }
}
