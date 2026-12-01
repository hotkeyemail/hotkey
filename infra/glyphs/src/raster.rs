//! Decode untrusted bitmaps and normalize every icon to a 128x128 PNG tile.

use std::borrow::Cow;
use std::fmt;
use std::io::Cursor;

use image::codecs::png::PngEncoder;
use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};

use crate::{stock, svg};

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
/// A full tile is about as wide as it is tall, unless its whole outline is solid. A tall mark
/// such as a stylised N can pass the other two tests and would be stretched into a cropped
/// red square.
const FILLED_MIN_ASPECT: f64 = 0.75;
const FILLED_SOLID_EDGE_SHARE: f64 = 0.95;
/// Logos are judged and cut at this size at most.
const WORKING_SIZE: u32 = 2 * OUTPUT_SIZE;
/// A badge, from a circle to a square with any corner radius, is about as wide as it is
/// tall, fills the ellipse inside its bounds and covers at least a circle's share of them.
const BADGE_MIN_ASPECT: f64 = 0.92;
const BADGE_DISC_RADIUS: f64 = 0.92;
const BADGE_DISC_SHARE: f64 = 0.98;
const BADGE_AREA_SHARE: f64 = 0.74;
/// A badge's rim must change gradually, bar a couple of sharp changes, so that extending
/// it outwards looks like more of the same background.
const RIM_SAMPLES: u32 = 180;
const RIM_STEP_TOLERANCE: u8 = 24;
const RIM_MAX_BREAKS: usize = 2;
/// How far inside an outline its colour is read, clear of the blended edge pixels.
const RIM_DEPTH: f64 = 2.0;
/// A frame of one flat colour around a badge is removed when the badge spans at least this
/// share of each side and stands out from it by this much.
const FRAMED_BADGE_MIN_SPAN: f64 = 0.88;
const FRAME_TOLERANCE: u8 = 12;
const FRAME_CONTRAST: u8 = 40;
const FRAME_FRINGE: u32 = 2;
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
    /// The stock icon of a website platform, which names the platform and not the sender.
    PlatformDefault,
}

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Undecodable => "image could not be decoded",
            Self::UnsupportedFormat => "image format is not accepted",
            Self::TooLarge => "image is larger than the pixel cap",
            Self::TooSmall => "image is below the quality floor",
            Self::Blank => "image has nothing visible in it",
            Self::PlatformDefault => "image is a website platform's stock icon",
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

fn channel_distance(a: Rgba<u8>, b: Rgba<u8>) -> u8 {
    a.0[..3]
        .iter()
        .zip(&b.0[..3])
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0)
}

fn crop_to_visible(source: &RgbaImage) -> Option<RgbaImage> {
    let (left, top, right, bottom) = visible_bounds(source)?;
    Some(imageops::crop_imm(source, left, top, right - left + 1, bottom - top + 1).to_image())
}

fn covered_share(image: &RgbaImage) -> f64 {
    let visible = image
        .pixels()
        .filter(|pixel| pixel[3] >= VISIBLE_ALPHA)
        .count();
    visible as f64 / (f64::from(image.width()) * f64::from(image.height()))
}

/// The pixels connected to the border through pixels that `passes` accepts.
fn reachable_from_border(image: &RgbaImage, passes: impl Fn(Rgba<u8>) -> bool) -> Vec<bool> {
    let (width, height) = image.dimensions();
    let mut reached = vec![false; width as usize * height as usize];
    let mut pending: Vec<(u32, u32)> = (0..width)
        .flat_map(|x| [(x, 0), (x, height - 1)])
        .chain((0..height).flat_map(|y| [(0, y), (width - 1, y)]))
        .collect();
    while let Some((x, y)) = pending.pop() {
        let index = (y * width + x) as usize;
        if reached[index] || !passes(*image.get_pixel(x, y)) {
            continue;
        }
        reached[index] = true;
        if x > 0 {
            pending.push((x - 1, y));
        }
        if y > 0 {
            pending.push((x, y - 1));
        }
        if x + 1 < width {
            pending.push((x + 1, y));
        }
        if y + 1 < height {
            pending.push((x, y + 1));
        }
    }
    reached
}

/// The first solid colour on the way from `(x, y)` to `(to_x, to_y)`, read a little
/// inside the outline.
fn colour_towards(image: &RgbaImage, x: f64, y: f64, to_x: f64, to_y: f64) -> Option<Rgba<u8>> {
    let length = (to_x - x).hypot(to_y - y);
    if length < 1.0 {
        return None;
    }
    let (step_x, step_y) = ((to_x - x) / length, (to_y - y) / length);
    let at = |distance: f64| {
        let column = (x + step_x * distance).floor();
        let row = (y + step_y * distance).floor();
        (column >= 0.0 && row >= 0.0)
            .then(|| image.get_pixel_checked(column as u32, row as u32))
            .flatten()
            .filter(|pixel| pixel[3] >= SOLID_ALPHA)
            .copied()
    };
    let mut distance = 0.0;
    while distance <= length {
        if let Some(outline) = at(distance) {
            return Some(at(distance + RIM_DEPTH).unwrap_or(outline));
        }
        distance += 1.0;
    }
    None
}

fn has_smooth_rim(image: &RgbaImage) -> bool {
    let centre_x = f64::from(image.width()) / 2.0;
    let centre_y = f64::from(image.height()) / 2.0;
    let rim: Vec<Rgba<u8>> = (0..RIM_SAMPLES)
        .filter_map(|sample| {
            let angle = f64::from(sample) / f64::from(RIM_SAMPLES) * std::f64::consts::TAU;
            let x = centre_x + angle.cos() * (centre_x - 0.5);
            let y = centre_y + angle.sin() * (centre_y - 0.5);
            colour_towards(image, x, y, centre_x, centre_y)
        })
        .collect();
    let breaks = rim
        .iter()
        .zip(rim.iter().cycle().skip(1))
        .filter(|(a, b)| channel_distance(**a, **b) > RIM_STEP_TOLERANCE)
        .count();
    rim.len() == RIM_SAMPLES as usize && breaks <= RIM_MAX_BREAKS
}

/// Whether a cropped logo is a solid circle or rounded square that can become a square.
fn is_badge(image: &RgbaImage) -> bool {
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    if width.min(height) / width.max(height) < BADGE_MIN_ASPECT
        || covered_share(image) < BADGE_AREA_SHARE
    {
        return false;
    }
    let (mut inside, mut solid) = (0_u32, 0_u32);
    for (x, y, pixel) in image.enumerate_pixels() {
        let dx = (f64::from(x) + 0.5) / width * 2.0 - 1.0;
        let dy = (f64::from(y) + 0.5) / height * 2.0 - 1.0;
        if dx.hypot(dy) <= BADGE_DISC_RADIUS {
            inside += 1;
            solid += u32::from(pixel[3] >= SOLID_ALPHA);
        }
    }
    f64::from(solid) >= f64::from(inside) * BADGE_DISC_SHARE && has_smooth_rim(image)
}

fn clear(image: &RgbaImage, removed: &[bool]) -> RgbaImage {
    let mut cut = image.clone();
    for (pixel, removed) in cut.pixels_mut().zip(removed) {
        if *removed {
            *pixel = Rgba([0, 0, 0, 0]);
        }
    }
    cut
}

/// The badge inside a flat frame, such as the white corners baked around a rounded icon.
fn unframe(image: &RgbaImage) -> Option<RgbaImage> {
    let (width, height) = image.dimensions();
    let frame = *image.get_pixel(0, 0);
    let is_frame = |pixel: Rgba<u8>| {
        pixel[3] >= SOLID_ALPHA && channel_distance(pixel, frame) <= FRAME_TOLERANCE
    };
    let corners = [(width - 1, 0), (0, height - 1), (width - 1, height - 1)];
    if !is_frame(frame)
        || !corners
            .iter()
            .all(|&(x, y)| is_frame(*image.get_pixel(x, y)))
    {
        return None;
    }
    let mut removed = reachable_from_border(image, is_frame);
    let (left, top, right, bottom) = visible_bounds(&clear(image, &removed))?;
    let spans =
        |inner: u32, outer: u32| f64::from(inner) >= f64::from(outer) * FRAMED_BADGE_MIN_SPAN;
    if !spans(right - left + 1, width) || !spans(bottom - top + 1, height) {
        return None;
    }
    for _ in 0..FRAME_FRINGE {
        let previous = removed.clone();
        let was = |x: u32, y: u32| previous[(y * width + x) as usize];
        for y in 0..height {
            for x in 0..width {
                if (x > 0 && was(x - 1, y))
                    || (y > 0 && was(x, y - 1))
                    || (x + 1 < width && was(x + 1, y))
                    || (y + 1 < height && was(x, y + 1))
                {
                    removed[(y * width + x) as usize] = true;
                }
            }
        }
    }
    let badge = crop_to_visible(&clear(image, &removed))?;
    if !is_badge(&badge) {
        return None;
    }
    let edge = colour_towards(
        &badge,
        f64::from(badge.width()) / 2.0,
        0.5,
        f64::from(badge.width()) / 2.0,
        f64::from(badge.height()) / 2.0,
    )?;
    (channel_distance(edge, frame) > FRAME_CONTRAST).then_some(badge)
}

/// Squares a full tile: everything outside the logo's outline takes the colour of the
/// outline nearest to it on the way to the centre. Holes inside the logo take `holes`.
fn extend_to_square(placed: &RgbaImage, left: u32, top: u32, holes: Rgba<u8>) -> RgbaImage {
    let mut canvas = RgbaImage::new(OUTPUT_SIZE, OUTPUT_SIZE);
    imageops::replace(&mut canvas, placed, i64::from(left), i64::from(top));
    let outside = reachable_from_border(&canvas, |pixel| pixel[3] < u8::MAX);
    let centre = f64::from(OUTPUT_SIZE) / 2.0;
    let mut tile = RgbaImage::from_pixel(OUTPUT_SIZE, OUTPUT_SIZE, holes);
    for ((x, y, pixel), outside) in tile.enumerate_pixels_mut().zip(outside) {
        if outside
            && let Some(colour) = colour_towards(
                &canvas,
                f64::from(x) + 0.5,
                f64::from(y) + 0.5,
                centre,
                centre,
            )
        {
            *pixel = Rgba([colour[0], colour[1], colour[2], u8::MAX]);
        }
    }
    imageops::overlay(&mut tile, &canvas, 0, 0);
    tile
}

/// Turns any logo into one square, opaque tile.
///
/// Logos arrive in every shape: rounded squares and circles leave gaps in a square tile,
/// some bake those gaps in as a flat frame, and a narrow mark floats in transparent
/// margins. Each logo is measured instead:
///
/// - Its transparent margins are cropped away, as is a flat frame around a badge.
/// - A badge (a circle or rounded square with a smooth rim) or a logo that covers most of
///   its bounds with a solid edge is a full tile: it fills the tile and its outline is
///   extended to the square's corners.
/// - Anything else is a mark on transparency (an N): it is centred with an even margin on
///   a light tile, or a dark one when the mark itself is light.
///
/// Returns `None` when nothing in the image is visible.
#[must_use]
pub fn compose_tile(source: &RgbaImage) -> Option<RgbaImage> {
    let mut cropped = crop_to_visible(source)?;
    if cropped.width().max(cropped.height()) > WORKING_SIZE {
        cropped = crop_to_visible(&resize_within(&cropped, WORKING_SIZE))?;
    }
    if let Some(badge) = unframe(&cropped) {
        cropped = badge;
    }
    let (width, height) = cropped.dimensions();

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
    let edge_share = f64::from(solid) / f64::from(edge);
    let near_square =
        f64::from(width.min(height)) / f64::from(width.max(height)) >= FILLED_MIN_ASPECT;
    let square_edged = solid > 0
        && edge_share >= FILLED_EDGE_SHARE
        && covered_share(&cropped) >= FILLED_AREA_SHARE
        && (near_square || edge_share >= FILLED_SOLID_EDGE_SHARE);
    if square_edged || is_badge(&cropped) {
        let average = |total: u64| u8::try_from(total / u64::from(solid.max(1))).unwrap_or(u8::MAX);
        let holes = Rgba([average(sum[0]), average(sum[1]), average(sum[2]), u8::MAX]);
        let placed = resize_within(&cropped, OUTPUT_SIZE);
        let left = (OUTPUT_SIZE - placed.width()) / 2;
        let top = (OUTPUT_SIZE - placed.height()) / 2;
        return Some(extend_to_square(&placed, left, top, holes));
    }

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
    let background = if light { DARK_TILE } else { LIGHT_TILE };

    let margin = (f64::from(OUTPUT_SIZE) * MARK_PADDING).round() as u32;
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
    let tile = compose_tile(&decoded).ok_or(RasterError::Blank)?;
    if stock::is_platform_icon(&tile) {
        return Err(RasterError::PlatformDefault);
    }
    encode_png(&tile)
}

#[cfg(test)]
mod tests {
    use super::{
        FILLED_AREA_SHARE, OUTPUT_SIZE, RasterError, compose_tile, covered_share, decode_bitmap,
        encode_png, normalize_site_icon, resize_within,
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
    fn a_tall_mark_that_nearly_fills_its_bounds_is_not_stretched_into_a_tile() {
        let red = Rgba([229, 9, 20, 255]);
        let n = RgbaImage::from_fn(36, 64, |x, y| {
            let bar = !(11..25).contains(&x);
            let slope = f64::from(x) * (64.0 / 36.0);
            let diagonal = (slope - f64::from(y)).abs() < 20.0;
            if bar || diagonal { red } else { CLEAR }
        });
        assert!(
            covered_share(&n) >= FILLED_AREA_SHARE,
            "the fixture is dense enough to fool coverage"
        );
        let output = tile(&n);
        assert_eq!(output.get_pixel(2, 2).0, [255, 255, 255, 255], "light tile");
        assert_eq!(
            output.get_pixel(125, 125).0,
            [255, 255, 255, 255],
            "light tile"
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

    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const BLUE: Rgba<u8> = Rgba([20, 60, 200, 255]);

    fn from_centre(x: u32, y: u32) -> f64 {
        (f64::from(x) - 63.5).hypot(f64::from(y) - 63.5)
    }

    fn rounded(x: u32, y: u32, radius: f64) -> bool {
        let into = |value: u32| (radius - f64::from(value.min(127 - value))).max(0.0);
        into(x).hypot(into(y)) <= radius
    }

    fn corners(tile: &RgbaImage) -> [[u8; 4]; 4] {
        [(0, 0), (127, 0), (0, 127), (127, 127)].map(|(x, y)| tile.get_pixel(x, y).0)
    }

    fn assert_near(actual: [u8; 4], expected: Rgba<u8>) {
        assert!(
            actual
                .iter()
                .zip(expected.0)
                .all(|(a, b)| a.abs_diff(b) <= 8),
            "{actual:?} is not near {expected:?}"
        );
    }

    #[test]
    fn a_circle_badge_becomes_a_square_of_its_rim_colour() {
        let source = image(128, |x, y| match from_centre(x, y) {
            distance if distance <= 20.0 => WHITE,
            distance if distance <= 63.5 => BLUE,
            _ => CLEAR,
        });
        let output = tile(&source);
        for corner in corners(&output) {
            assert_near(corner, BLUE);
        }
        assert_near(output.get_pixel(64, 64).0, WHITE);
    }

    #[test]
    fn a_very_rounded_square_is_squared() {
        let source = image(128, |x, y| if rounded(x, y, 48.0) { BLUE } else { CLEAR });
        for corner in corners(&tile(&source)) {
            assert_near(corner, BLUE);
        }
    }

    #[test]
    fn a_rounded_gradient_continues_into_its_corners() {
        let shade = |y: u32| Rgba([u8::try_from(y).expect("small"), 40, 180, 255]);
        let source = image(
            128,
            |x, y| if rounded(x, y, 30.0) { shade(y) } else { CLEAR },
        );
        let output = tile(&source);
        assert!(output.get_pixel(1, 1)[0] < 40, "top corner stays dark");
        assert!(
            output.get_pixel(1, 126)[0] > 88,
            "bottom corner stays light"
        );
    }

    #[test]
    fn white_corners_baked_around_a_rounded_icon_are_removed() {
        let source = image(128, |x, y| if rounded(x, y, 28.0) { BLUE } else { WHITE });
        for corner in corners(&tile(&source)) {
            assert_near(corner, BLUE);
        }
    }

    #[test]
    fn a_framed_badge_is_measured_before_its_fringe_is_trimmed() {
        let source = image(64, |x, y| {
            let inside = (3..61).contains(&x) && (3..61).contains(&y);
            if inside && rounded((x - 3) * 127 / 57, (y - 3) * 127 / 57, 28.0) {
                BLUE
            } else {
                WHITE
            }
        });
        for corner in corners(&tile(&source)) {
            assert!(corner[0] < 48 && corner[2] > 160, "{corner:?} is not blue");
        }
    }

    #[test]
    fn a_small_mark_on_an_opaque_background_is_left_alone() {
        let source = image(128, |x, y| {
            if from_centre(x, y) <= 40.0 {
                BLUE
            } else {
                WHITE
            }
        });
        let output = tile(&source);
        assert_eq!(corners(&output), [WHITE.0; 4]);
        assert_eq!(output.get_pixel(64, 4).0, WHITE.0);
    }

    #[test]
    fn a_ring_and_a_segmented_disc_stay_marks() {
        let ring = image(128, |x, y| {
            if (40.0..=63.5).contains(&from_centre(x, y)) {
                BLUE
            } else {
                CLEAR
            }
        });
        assert_eq!(tile(&ring).get_pixel(2, 2).0, WHITE.0);
        let segments = image(128, |x, y| match (x < 64, y < 64) {
            _ if from_centre(x, y) > 63.5 => CLEAR,
            (true, true) => BLUE,
            (false, true) => Rgba([220, 30, 30, 255]),
            (true, false) => Rgba([30, 160, 60, 255]),
            (false, false) => Rgba([240, 190, 20, 255]),
        });
        let output = tile(&segments);
        assert_eq!(output.get_pixel(2, 2).0, WHITE.0);
        assert_eq!(output.get_pixel(64, 4).0, WHITE.0, "keeps its margin");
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
