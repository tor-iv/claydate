//! Upload pipeline, matching src/lib/image.ts: accept JPEG/PNG/WebP by magic
//! bytes, apply EXIF orientation, shrink to ≤1200px wide, save as JPEG q82.

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use jpeg_decoder::PixelFormat;
use std::io::Cursor;

pub const MAX_WIDTH: u32 = 1200;
pub const JPEG_QUALITY: u8 = 82;
/// Decode limits. A 5 MB upload can still claim enormous dimensions (a PNG of
/// zeros compresses ~1000:1), so refuse anything past ~50 megapixels before
/// allocating. 50 MP covers phone cameras' high-res modes.
const MAX_SIDE: u32 = 12_000;
const MAX_PIXELS: u64 = 50_000_000;
/// Progressive JPEGs keep every DCT coefficient (2 bytes per sample) until
/// the last scan, and PNG/WebP decode at full size, so those get a lower cap:
/// 16 MP is ~100 MB at worst, still above any phone's default photo size.
const MAX_PIXELS_FULL_DECODE: u64 = 16_000_000;
const MAX_ALLOC: u64 = 160 * 1024 * 1024;

pub enum PhotoError {
    Unsupported,
    /// Dimensions past the decode limits
    TooLarge,
    Processing(String),
}

fn check_size(w: u32, h: u32, max_pixels: u64) -> Result<(), PhotoError> {
    if w > MAX_SIDE || h > MAX_SIDE || w as u64 * h as u64 > max_pixels {
        return Err(PhotoError::TooLarge);
    }
    Ok(())
}

/// JPEG with shrink-on-load (what sharp/libvips do): the IDCT can decode
/// straight to 1/2, 1/4 or 1/8 size, so a 48 MP photo never exists in memory
/// at full size. Picks the smallest scale that keeps both sides at least
/// MAX_WIDTH (when they were), since EXIF may turn either side into the width.
fn decode_jpeg(bytes: &[u8]) -> Result<(DynamicImage, Option<Orientation>), PhotoError> {
    let err = |e: jpeg_decoder::Error| PhotoError::Processing(e.to_string());
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    d.read_info().map_err(err)?;
    let info = d.info().ok_or_else(|| PhotoError::Processing("no jpeg header".into()))?;
    let (w, h) = (info.width as u32, info.height as u32);
    let sequential = info.coding_process == jpeg_decoder::CodingProcess::DctSequential;
    check_size(w, h, if sequential { MAX_PIXELS } else { MAX_PIXELS_FULL_DECODE })?;
    d.set_max_decoding_buffer_size(MAX_ALLOC as usize);
    let need = |len: u32| len.min(MAX_WIDTH) as f64 / len as f64;
    if need(w) >= need(h) {
        d.scale(w.min(MAX_WIDTH) as u16, u16::MAX).map_err(err)?;
    } else {
        d.scale(u16::MAX, h.min(MAX_WIDTH) as u16).map_err(err)?;
    }
    let px = d.decode().map_err(err)?;
    let info = d.info().ok_or_else(|| PhotoError::Processing("no jpeg header".into()))?;
    let (w, h) = (info.width as u32, info.height as u32);
    let bad = || PhotoError::Processing("jpeg size mismatch".into());
    let img = match info.pixel_format {
        PixelFormat::RGB24 => DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, px).ok_or_else(bad)?),
        PixelFormat::L8 => DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, px).ok_or_else(bad)?),
        PixelFormat::L16 => {
            let v: Vec<u16> = px.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
            DynamicImage::ImageLuma16(image::ImageBuffer::from_raw(w, h, v).ok_or_else(bad)?)
        }
        PixelFormat::CMYK32 => {
            let rgb: Vec<u8> = px
                .chunks_exact(4)
                .flat_map(|p| {
                    let k = 255 - p[3] as u16;
                    [0, 1, 2].map(|i| ((255 - p[i] as u16) * k / 255) as u8)
                })
                .collect();
            DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, rgb).ok_or_else(bad)?)
        }
    };
    let orientation = d.exif_data().and_then(Orientation::from_exif_chunk);
    Ok((img, orientation))
}

/// PNG and WebP decode at full size: MAX_PIXELS_FULL_DECODE.
fn decode_other(bytes: &[u8], format: ImageFormat) -> Result<(DynamicImage, Option<Orientation>), PhotoError> {
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut decoder = reader.into_decoder().map_err(|e| PhotoError::Processing(e.to_string()))?;
    let (w, h) = decoder.dimensions();
    check_size(w, h, MAX_PIXELS_FULL_DECODE)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    decoder.set_limits(limits).map_err(|_| PhotoError::TooLarge)?;
    let orientation = decoder.orientation().ok();
    let img = DynamicImage::from_decoder(decoder).map_err(|e| PhotoError::Processing(e.to_string()))?;
    Ok((img, orientation))
}

pub fn process(bytes: &[u8]) -> Result<Vec<u8>, PhotoError> {
    let format = image::guess_format(bytes).map_err(|_| PhotoError::Unsupported)?;
    if !matches!(format, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) {
        return Err(PhotoError::Unsupported);
    }
    let (mut img, orientation) = if format == ImageFormat::Jpeg { decode_jpeg(bytes)? } else { decode_other(bytes, format)? };
    // Shrink first, then rotate the small image: rotating a full-size photo
    // would allocate a second full-size copy. When EXIF turns the photo
    // sideways, the stored height becomes the displayed width.
    let sideways = matches!(
        orientation,
        Some(Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH)
    );
    let (shown_w, shown_h) = if sideways { (img.height(), img.width()) } else { (img.width(), img.height()) };
    if shown_w > MAX_WIDTH {
        let new_h = ((shown_h as u64 * MAX_WIDTH as u64) / shown_w as u64).max(1) as u32;
        let (rw, rh) = if sideways { (new_h, MAX_WIDTH) } else { (MAX_WIDTH, new_h) };
        // Box-average down to 2x the target first: it allocates only its
        // output, where the CatmullRom pass keeps a float copy of its input
        if rw.saturating_mul(2) < img.width() && rh.saturating_mul(2) < img.height() {
            img = img.thumbnail_exact(rw * 2, rh * 2);
        }
        img = img.resize_exact(rw, rh, image::imageops::FilterType::CatmullRom);
    }
    if let Some(o) = orientation {
        img.apply_orientation(o);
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

    #[test]
    fn refuses_decompression_bombs() {
        let png_of = |w: u32, h: u32| {
            let mut png = Vec::new();
            DynamicImage::new_luma8(w, h).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
            png
        };
        assert!(matches!(process(&png_of(13_000, 1)), Err(PhotoError::TooLarge)));
        assert!(matches!(process(&png_of(10_000, 5_100)), Err(PhotoError::TooLarge)));
        assert!(matches!(process(&png_of(5_000, 3_300)), Err(PhotoError::TooLarge)));
    }

    #[test]
    fn big_jpegs_shrink_on_load() {
        let mut jpg = Vec::new();
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(4000, 3000, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])));
        img.write_to(&mut Cursor::new(&mut jpg), ImageFormat::Jpeg).unwrap();
        let Ok(out) = process(&jpg) else { panic!("jpeg should process") };
        let out = image::load_from_memory(&out).unwrap();
        assert_eq!((out.width(), out.height()), (1200, 900));
        // small ones pass through at their own size
        let mut small = Vec::new();
        DynamicImage::new_rgb8(640, 480).write_to(&mut Cursor::new(&mut small), ImageFormat::Jpeg).unwrap();
        let Ok(out) = process(&small) else { panic!() };
        assert_eq!(image::load_from_memory(&out).unwrap().width(), 640);
    }

    #[test]
    fn exif_rotation_is_applied_after_shrinking() {
        let mut jpg = Vec::new();
        DynamicImage::new_rgb8(4000, 3000).write_to(&mut Cursor::new(&mut jpg), ImageFormat::Jpeg).unwrap();
        // APP1 Exif with Orientation = 6 (rotate 90° clockwise), right after SOI
        let tiff: &[u8] = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut app1 = vec![0xFF, 0xE1];
        app1.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(tiff);
        jpg.splice(2..2, app1);
        let Ok(out) = process(&jpg) else { panic!("jpeg should process") };
        let out = image::load_from_memory(&out).unwrap();
        assert_eq!((out.width(), out.height()), (1200, 1600));
    }
}
