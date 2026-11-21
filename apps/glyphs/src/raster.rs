//! Decode untrusted bitmaps and normalize every icon to a 128x128 PNG.

use std::fmt;
use std::io::Cursor;

use image::codecs::png::PngEncoder;
use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};

/// Edge length of every icon the server returns.
pub const OUTPUT_SIZE: u32 = 128;
/// Bitmaps whose short side is smaller look blurry at the output size.
pub const MIN_BITMAP_SIDE: u32 = 64;
/// Refuse to decode anything larger, against decompression bombs.
const MAX_PIXELS: u64 = 16_000_000;
const MAX_SIDE: u32 = 8_192;
const MAX_ALLOC_BYTES: u64 = 128 * 1024 * 1024;

/// Why a source image cannot become an icon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RasterError {
    /// The bytes are not a decodable image.
    Undecodable,
    /// A format the server does not accept (only PNG, ICO, JPEG and WebP bitmaps).
    UnsupportedFormat,
    /// The image exceeds the pixel cap.
    TooLarge,
    /// The short side is under [`MIN_BITMAP_SIDE`].
    TooSmall,
}

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Undecodable => "image could not be decoded",
            Self::UnsupportedFormat => "image format is not accepted",
            Self::TooLarge => "image is larger than the pixel cap",
            Self::TooSmall => "image is below the quality floor",
        })
    }
}

impl std::error::Error for RasterError {}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, RasterError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| RasterError::Undecodable)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC_BYTES);
    reader.limits(limits);
    match reader.format() {
        Some(ImageFormat::Png | ImageFormat::Ico | ImageFormat::Jpeg | ImageFormat::WebP) => {
            Ok(reader)
        }
        Some(_) => Err(RasterError::UnsupportedFormat),
        None => Err(RasterError::Undecodable),
    }
}

/// Decodes a PNG, ICO, JPEG or WebP bitmap within the pixel cap.
///
/// # Errors
/// Returns a [`RasterError`] when the bytes are not an acceptable bitmap.
pub fn decode_bitmap(bytes: &[u8]) -> Result<RgbaImage, RasterError> {
    let (width, height) = reader(bytes)?
        .into_dimensions()
        .map_err(|_| RasterError::Undecodable)?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(RasterError::TooLarge);
    }
    reader(bytes)?
        .decode()
        .map(|decoded| decoded.to_rgba8())
        .map_err(|_| RasterError::Undecodable)
}

fn premultiply(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = u8::try_from((u32::from(*channel) * alpha + 127) / 255).unwrap_or(u8::MAX);
        }
    }
}

fn unpremultiply(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 {
            *pixel = Rgba([0, 0, 0, 0]);
            continue;
        }
        for channel in &mut pixel.0[..3] {
            *channel =
                u8::try_from((u32::from(*channel) * 255 + alpha / 2) / alpha).unwrap_or(u8::MAX);
        }
    }
}

/// Fits `source` inside the output canvas, keeping its aspect ratio, with
/// transparent padding. Never crops.
#[must_use]
pub fn fit_to_canvas(source: &RgbaImage) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(OUTPUT_SIZE, OUTPUT_SIZE, Rgba([0, 0, 0, 0]));
    let (width, height) = source.dimensions();
    if width == 0 || height == 0 {
        return canvas;
    }
    let longest = width.max(height);
    let scaled = |side: u32| {
        let value = (u64::from(side) * u64::from(OUTPUT_SIZE) + u64::from(longest) / 2)
            / u64::from(longest);
        u32::try_from(value)
            .unwrap_or(OUTPUT_SIZE)
            .clamp(1, OUTPUT_SIZE)
    };
    let (new_width, new_height) = (scaled(width), scaled(height));
    let mut working = source.clone();
    premultiply(&mut working);
    let mut resized = imageops::resize(&working, new_width, new_height, FilterType::Lanczos3);
    unpremultiply(&mut resized);
    let x = i64::from((OUTPUT_SIZE - new_width) / 2);
    let y = i64::from((OUTPUT_SIZE - new_height) / 2);
    imageops::replace(&mut canvas, &resized, x, y);
    canvas
}

/// Encodes an RGBA image as PNG.
///
/// # Errors
/// Returns [`RasterError::Undecodable`] if encoding fails.
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, RasterError> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|_| RasterError::Undecodable)?;
    Ok(out)
}

/// Decodes a site icon, applies the quality floor and returns the output PNG.
///
/// # Errors
/// Returns a [`RasterError`] when the bytes are not an acceptable, large enough bitmap.
pub fn normalize_bitmap(bytes: &[u8]) -> Result<Vec<u8>, RasterError> {
    let decoded = decode_bitmap(bytes)?;
    if decoded.width().min(decoded.height()) < MIN_BITMAP_SIDE {
        return Err(RasterError::TooSmall);
    }
    encode_png(&fit_to_canvas(&decoded))
}

#[cfg(test)]
mod tests {
    use super::{
        OUTPUT_SIZE, RasterError, decode_bitmap, encode_png, fit_to_canvas, normalize_bitmap,
    };
    use image::{GrayImage, Rgba, RgbaImage};

    fn png(width: u32, height: u32, color: Rgba<u8>) -> Vec<u8> {
        encode_png(&RgbaImage::from_pixel(width, height, color)).expect("synthetic image encodes")
    }

    #[test]
    fn wide_images_are_padded_never_cropped() {
        let bytes = png(200, 100, Rgba([200, 20, 20, 255]));
        let output =
            decode_bitmap(&normalize_bitmap(&bytes).expect("accepted")).expect("output decodes");
        assert_eq!(output.dimensions(), (OUTPUT_SIZE, OUTPUT_SIZE));
        assert_eq!(output.get_pixel(64, 64)[3], 255);
        assert_eq!(
            output.get_pixel(64, 5)[3],
            0,
            "top padding stays transparent"
        );
        assert_eq!(
            output.get_pixel(64, 122)[3],
            0,
            "bottom padding stays transparent"
        );
        assert_eq!(output.get_pixel(1, 64)[3], 255, "full width is kept");
    }

    #[test]
    fn transparent_edges_do_not_darken() {
        let mut source = RgbaImage::from_pixel(80, 80, Rgba([255, 255, 255, 0]));
        for x in 20..60 {
            for y in 20..60 {
                source.put_pixel(x, y, Rgba([240, 240, 240, 255]));
            }
        }
        let fitted = fit_to_canvas(&source);
        let edge_alpha_pixels = fitted
            .pixels()
            .filter(|pixel| pixel[3] >= 64 && pixel[3] < 255)
            .collect::<Vec<_>>();
        assert!(
            !edge_alpha_pixels.is_empty(),
            "fixture must produce partial-alpha edges"
        );
        for pixel in edge_alpha_pixels {
            assert!(
                pixel[0] > 200,
                "edge pixel {pixel:?} was darkened by premultiplication"
            );
        }
    }

    #[test]
    fn rejects_bitmaps_under_the_quality_floor() {
        let bytes = png(48, 200, Rgba([1, 2, 3, 255]));
        assert_eq!(normalize_bitmap(&bytes), Err(RasterError::TooSmall));
        let ok = png(64, 64, Rgba([1, 2, 3, 255]));
        assert!(normalize_bitmap(&ok).is_ok());
    }

    #[test]
    fn rejects_garbage_and_unsupported_formats() {
        assert_eq!(
            decode_bitmap(b"not an image at all").map(|_| ()),
            Err(RasterError::Undecodable)
        );
        assert_eq!(
            decode_bitmap(b"").map(|_| ()),
            Err(RasterError::Undecodable)
        );
        assert_eq!(
            decode_bitmap(b"GIF89a\x01\x00\x01\x00\x00\x00\x00;").map(|_| ()),
            Err(RasterError::UnsupportedFormat)
        );
    }

    #[test]
    fn refuses_images_over_the_pixel_cap_before_decoding() {
        let huge = GrayImage::new(5_000, 5_000);
        let mut bytes = Vec::new();
        image::DynamicImage::ImageLuma8(huge)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .expect("synthetic image encodes");
        assert_eq!(
            decode_bitmap(&bytes).map(|_| ()),
            Err(RasterError::TooLarge)
        );
    }

    #[test]
    fn output_is_always_png() {
        let bytes = png(100, 100, Rgba([9, 9, 9, 255]));
        let output = normalize_bitmap(&bytes).expect("accepted");
        assert!(output.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
