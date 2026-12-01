//! Decode untrusted bitmaps and normalize every icon to a 128x128 PNG tile.

use std::borrow::Cow;
use std::fmt;
use std::io::Cursor;

use image::codecs::png::PngEncoder;
use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};

use crate::svg;

/// Edge length of every icon the server returns.
pub const OUTPUT_SIZE: u32 = 128;
/// Pixels at least this opaque count as part of the logo.
const VISIBLE_ALPHA: u8 = 24;
/// Pixels at least this opaque count as solid, for judging the edge.
const SOLID_ALPHA: u8 = 200;
/// A logo whose edge is at least this solid is a candidate for a full tile.
const FILLED_EDGE_SHARE: f64 = 0.5;
/// A full tile also covers most of its bounding box: a rounded square covers about 95% of
/// it, a circle 78% and a mark like an N about half, however solid its outline.
const FILLED_AREA_SHARE: f64 = 0.8;
/// A mark at least this light (0 to 255) is lost on white, so it gets a dark tile.
const LIGHT_MARK_LUMINANCE: f64 = 200.0;
const LIGHT_TILE: [u8; 3] = [255, 255, 255];
const DARK_TILE: [u8; 3] = [28, 28, 30];
/// The margin around a mark, as a share of the tile.
const MARK_PADDING: f64 = 0.16;
/// Bitmaps whose short side is smaller look blurry at the output size.
pub const MIN_BITMAP_SIDE: u32 = 64;
/// Refuse to decode anything larger, against decompression bombs.
const MAX_PIXELS: u64 = 16_000_000;
const MAX_SIDE: u32 = 8_192;
const MAX_ALLOC_BYTES: u64 = 128 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const ICO_SIGNATURE: &[u8] = &[0, 0, 1, 0];
const ICO_HEADER_BYTES: usize = 6;
const ICO_ENTRY_BYTES: usize = 16;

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
    /// Nothing in the image is visible (it is fully transparent).
    Blank,
}

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Undecodable => "image could not be decoded",
            Self::UnsupportedFormat => "image format is not accepted",
            Self::TooLarge => "image is larger than the pixel cap",
            Self::TooSmall => "image is below the quality floor",
            Self::Blank => "image has nothing visible in it",
        })
    }
}

impl std::error::Error for RasterError {}

fn largest_ico_entry(bytes: &[u8]) -> Option<Cow<'_, [u8]>> {
    let count = u16::from_le_bytes(bytes.get(4..ICO_HEADER_BYTES)?.try_into().ok()?);
    let directory =
        bytes.get(ICO_HEADER_BYTES..ICO_HEADER_BYTES + usize::from(count) * ICO_ENTRY_BYTES)?;
    let side = |value: u8| if value == 0 { 256 } else { u32::from(value) };
    let (entries, _) = directory.as_chunks::<ICO_ENTRY_BYTES>();
    let entry = entries.iter().max_by_key(|entry| {
        (
            u16::from_le_bytes([entry[6], entry[7]]),
            side(entry[0]) * side(entry[1]),
        )
    })?;
    let offset = u32::from_le_bytes(entry[12..].try_into().ok()?);
    let image = bytes.get(usize::try_from(offset).ok()?..)?;
    if image.starts_with(PNG_SIGNATURE) {
        return Some(Cow::Borrowed(image));
    }
    let single_offset = u32::try_from(ICO_HEADER_BYTES + ICO_ENTRY_BYTES).ok()?;
    let mut single = [ICO_SIGNATURE, &1_u16.to_le_bytes(), &entry[..12]].concat();
    single.extend_from_slice(&single_offset.to_le_bytes());
    single.extend_from_slice(image);
    Some(Cow::Owned(single))
}

fn bounded_source(bytes: &[u8]) -> Result<Cow<'_, [u8]>, RasterError> {
    if bytes.starts_with(ICO_SIGNATURE) {
        largest_ico_entry(bytes).ok_or(RasterError::Undecodable)
    } else {
        Ok(Cow::Borrowed(bytes))
    }
}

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
    let source = bounded_source(bytes)?;
    let (width, height) = reader(&source)?
        .into_dimensions()
        .map_err(|_| RasterError::Undecodable)?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(RasterError::TooLarge);
    }
    reader(&source)?
        .decode()
        .map(image::DynamicImage::into_rgba8)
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

/// Resizes `source` to fit inside `room` by `room`, keeping its aspect ratio and the colour
/// of its transparent edges. Never crops.
fn resize_within(source: &RgbaImage, room: u32) -> RgbaImage {
    let (width, height) = source.dimensions();
    let longest = width.max(height).max(1);
    let scaled = |side: u32| {
        let value =
            (u64::from(side) * u64::from(room) + u64::from(longest) / 2) / u64::from(longest);
        u32::try_from(value).unwrap_or(room).clamp(1, room)
    };
    let mut working = source.clone();
    premultiply(&mut working);
    let mut resized = imageops::resize(
        &working,
        scaled(width),
        scaled(height),
        FilterType::Lanczos3,
    );
    unpremultiply(&mut resized);
    resized
}

/// The rectangle of pixels at least [`VISIBLE_ALPHA`] opaque, as `(left, top, right, bottom)`
/// inclusive, or `None` when there are none.
fn visible_bounds(source: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in source.enumerate_pixels() {
        if pixel[3] >= VISIBLE_ALPHA {
            bounds = Some(match bounds {
                None => (x, y, x, y),
                Some((left, top, right, bottom)) => {
                    (left.min(x), top.min(y), right.max(x), bottom.max(y))
                }
            });
        }
    }
    bounds
}

/// Turns any logo into one square, opaque tile.
///
/// Logos arrive in every shape: a dark rounded square leaves white corners on a white
/// tile, and a narrow mark floats in transparent margins. Each logo is measured instead:
///
/// - Its transparent margins are cropped away.
/// - A logo that covers most of its bounds with a solid edge is a full tile (a rounded
///   square, a navy badge): it fills the tile, and the tile takes the edge's own colour so
///   a rounded corner leaves no gap.
/// - Anything else is a mark on transparency (an N): it is centred with an even margin on
///   a light tile, or a dark one when the mark itself is light.
///
/// Returns `None` when nothing in the image is visible.
#[must_use]
pub fn compose_tile(source: &RgbaImage) -> Option<RgbaImage> {
    let (left, top, right, bottom) = visible_bounds(source)?;
    let (width, height) = (right - left + 1, bottom - top + 1);
    let cropped = imageops::crop_imm(source, left, top, width, height).to_image();

    let mut edge = 0_u32;
    let mut solid = 0_u32;
    let mut sum = [0_u64; 3];
    let outline = (0..width)
        .flat_map(|x| [(x, 0), (x, height - 1)])
        .chain((1..height.saturating_sub(1)).flat_map(|y| [(0, y), (width - 1, y)]));
    for (x, y) in outline {
        edge += 1;
        let pixel = cropped.get_pixel(x, y);
        if pixel[3] >= SOLID_ALPHA {
            solid += 1;
            for (total, channel) in sum.iter_mut().zip(pixel.0) {
                *total += u64::from(channel);
            }
        }
    }
    let visible = cropped
        .pixels()
        .filter(|pixel| pixel[3] >= VISIBLE_ALPHA)
        .count();
    let covered = visible as f64 / (f64::from(width) * f64::from(height));
    let (background, padding) = if solid > 0
        && f64::from(solid) / f64::from(edge) >= FILLED_EDGE_SHARE
        && covered >= FILLED_AREA_SHARE
    {
        let average = |total: u64| u8::try_from(total / u64::from(solid)).unwrap_or(u8::MAX);
        ([average(sum[0]), average(sum[1]), average(sum[2])], 0.0)
    } else {
        let (mut weight, mut luminance) = (0.0_f64, 0.0_f64);
        for pixel in cropped.pixels() {
            let alpha = f64::from(pixel[3]);
            luminance += alpha
                * (0.2126 * f64::from(pixel[0])
                    + 0.7152 * f64::from(pixel[1])
                    + 0.0722 * f64::from(pixel[2]));
            weight += alpha;
        }
        let light = weight > 0.0 && luminance / weight >= LIGHT_MARK_LUMINANCE;
        (if light { DARK_TILE } else { LIGHT_TILE }, MARK_PADDING)
    };

    let margin = (f64::from(OUTPUT_SIZE) * padding).round() as u32;
    let placed = resize_within(&cropped, OUTPUT_SIZE - 2 * margin);
    let mut tile = RgbaImage::from_pixel(
        OUTPUT_SIZE,
        OUTPUT_SIZE,
        Rgba([background[0], background[1], background[2], 255]),
    );
    let x = i64::from((OUTPUT_SIZE - placed.width()) / 2);
    let y = i64::from((OUTPUT_SIZE - placed.height()) / 2);
    imageops::overlay(&mut tile, &placed, x, y);
    Some(tile)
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

/// Whether the bytes look like markup, and so an SVG icon rather than a bitmap.
fn is_markup(bytes: &[u8]) -> bool {
    bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .trim_ascii_start()
        .starts_with(b"<")
}

/// Decodes a site icon, applies the quality floor and returns the output PNG.
///
/// A vector icon has no size floor.
///
/// # Errors
/// Returns a [`RasterError`] when the bytes are not an acceptable SVG or an acceptable,
/// large enough bitmap.
pub fn normalize_site_icon(bytes: &[u8]) -> Result<Vec<u8>, RasterError> {
    let decoded = if is_markup(bytes) {
        svg::rasterize_site(bytes).map_err(|_| RasterError::Undecodable)?
    } else {
        let decoded = decode_bitmap(bytes)?;
        if decoded.width().min(decoded.height()) < MIN_BITMAP_SIDE {
            return Err(RasterError::TooSmall);
        }
        decoded
    };
    compose_tile(&decoded)
        .ok_or(RasterError::Blank)
        .and_then(|tile| encode_png(&tile))
}

#[cfg(test)]
mod tests {
    use super::{
        OUTPUT_SIZE, RasterError, compose_tile, decode_bitmap, encode_png, normalize_site_icon,
        resize_within,
    };
    use image::{GrayImage, Rgba, RgbaImage};

    fn png(width: u32, height: u32, color: Rgba<u8>) -> Vec<u8> {
        encode_png(&RgbaImage::from_pixel(width, height, color)).expect("synthetic image encodes")
    }

    const CLEAR: Rgba<u8> = Rgba([0, 0, 0, 0]);

    /// A square image where `paint(x, y)` gives each pixel.
    fn image(size: u32, paint: impl Fn(u32, u32) -> Rgba<u8>) -> RgbaImage {
        RgbaImage::from_fn(size, size, paint)
    }

    fn tile(source: &RgbaImage) -> RgbaImage {
        compose_tile(source).expect("something is visible")
    }

    #[test]
    fn every_tile_is_square_and_opaque() {
        let wide = image(100, |x, y| {
            if y > 30 && y < 60 && x > 5 {
                Rgba([200, 20, 20, 255])
            } else {
                CLEAR
            }
        });
        let output = tile(&wide);
        assert_eq!(output.dimensions(), (OUTPUT_SIZE, OUTPUT_SIZE));
        assert!(output.pixels().all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn a_rounded_dark_square_fills_the_tile_and_lends_it_its_colour() {
        let dark = Rgba([28, 28, 30, 255]);
        let source = image(128, |x, y| {
            let (dx, dy) = (x.min(127 - x), y.min(127 - y));
            let corner = dx < 20 && dy < 20;
            let outside = corner && f64::from(dx).hypot(f64::from(dy)) < 8.0;
            if outside { CLEAR } else { dark }
        });
        let output = tile(&source);
        assert_eq!(
            output.get_pixel(0, 0).0,
            [28, 28, 30, 255],
            "corner has no gap"
        );
        assert_eq!(output.get_pixel(64, 64).0, [28, 28, 30, 255]);
    }

    #[test]
    fn transparent_margins_are_cropped_and_a_full_badge_fills_the_tile() {
        let navy = Rgba([35, 47, 62, 255]);
        let source = image(128, |x, y| {
            if (30..98).contains(&x) && (40..88).contains(&y) {
                navy
            } else {
                CLEAR
            }
        });
        let output = tile(&source);
        assert_eq!(
            output.get_pixel(2, 64).0,
            [35, 47, 62, 255],
            "fills edge to edge"
        );
        assert_eq!(output.get_pixel(125, 64).0, [35, 47, 62, 255]);
    }

    #[test]
    fn a_mark_with_solid_bars_on_both_edges_is_still_a_mark() {
        let red = Rgba([229, 9, 20, 255]);
        let n = image(128, |x, y| {
            let inside = (40..88).contains(&x) && (20..108).contains(&y);
            let bar = !(52..76).contains(&x);
            let diagonal =
                (f64::from(x - 40.min(x)) * (88.0 / 48.0) - f64::from(y - 20.min(y))).abs() < 8.0;
            if inside && (bar || diagonal) {
                red
            } else {
                CLEAR
            }
        });
        let output = tile(&n);
        assert_eq!(output.get_pixel(2, 2).0, [255, 255, 255, 255], "light tile");
        assert_eq!(
            output.get_pixel(64, 4).0,
            [255, 255, 255, 255],
            "margin above the mark"
        );
        assert!(
            output.pixels().any(|pixel| pixel[0] > 200 && pixel[1] < 60),
            "the mark is drawn"
        );
    }

    #[test]
    fn a_light_mark_gets_a_dark_tile_so_it_is_not_lost() {
        let white = Rgba([255, 255, 255, 255]);
        let ring = image(128, |x, y| {
            let distance = f64::from(x as i32 - 64).hypot(f64::from(y as i32 - 64));
            if distance > 20.0 && distance < 30.0 {
                white
            } else {
                CLEAR
            }
        });
        assert_eq!(tile(&ring).get_pixel(2, 2).0, [28, 28, 30, 255]);
    }

    #[test]
    fn a_blank_image_has_no_tile() {
        assert!(compose_tile(&image(64, |_, _| CLEAR)).is_none());
        assert!(compose_tile(&image(64, |_, _| Rgba([9, 9, 9, 10]))).is_none());
        let blank = png(64, 64, CLEAR);
        assert_eq!(normalize_site_icon(&blank), Err(RasterError::Blank));
    }

    #[test]
    fn transparent_edges_do_not_darken() {
        let mut source = RgbaImage::from_pixel(80, 80, Rgba([255, 255, 255, 0]));
        for x in 20..60 {
            for y in 20..60 {
                source.put_pixel(x, y, Rgba([240, 240, 240, 255]));
            }
        }
        let resized = resize_within(&source, 50);
        let edge_alpha_pixels = resized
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
        assert_eq!(normalize_site_icon(&bytes), Err(RasterError::TooSmall));
        let ok = png(64, 64, Rgba([1, 2, 3, 255]));
        assert!(normalize_site_icon(&ok).is_ok());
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
        let output = normalize_site_icon(&bytes).expect("accepted");
        assert!(output.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
