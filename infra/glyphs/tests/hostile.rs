//! Oversized and malformed images, SVG and HTML.

use std::io::Cursor;

use glyphs::raster::{RasterError, decode_bitmap, encode_png, normalize_bitmap};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, ImageFormat, Rgba, RgbaImage};

fn sample(side: u32) -> RgbaImage {
    RgbaImage::from_pixel(side, side, Rgba([20, 80, 160, 255]))
}

fn encoded(format: ImageFormat) -> Vec<u8> {
    let image = image::DynamicImage::ImageRgba8(sample(96));
    let image = if format == ImageFormat::Jpeg {
        image::DynamicImage::ImageRgb8(image.to_rgb8())
    } else {
        image
    };
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), format)
        .expect("synthetic image encodes");
    bytes
}

fn ico(entries: &[(u8, u8, u16, &[u8])]) -> Vec<u8> {
    let count = u16::try_from(entries.len()).expect("few entries");
    let mut bytes = [[0, 0, 1, 0].as_slice(), &count.to_le_bytes()].concat();
    let mut offset = 6 + 16 * u32::from(count);
    for (width, height, bits, data) in entries {
        let size = u32::try_from(data.len()).expect("small entry");
        bytes.extend_from_slice(&[*width, *height, 0, 0, 1, 0]);
        bytes.extend_from_slice(&bits.to_le_bytes());
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes.extend_from_slice(&offset.to_le_bytes());
        offset += size;
    }
    for (_, _, _, data) in entries {
        bytes.extend_from_slice(data);
    }
    bytes
}

fn bitmap_entry(side: u32) -> Vec<u8> {
    let mut data = Vec::new();
    for value in [40, side, side * 2] {
        data.extend_from_slice(&value.to_le_bytes());
    }
    data.extend_from_slice(&[1, 0, 32, 0]);
    data.extend_from_slice(&[0; 24]);
    for _ in 0..side * side {
        data.extend_from_slice(&[160, 80, 20, 255]);
    }
    let mask_row = side.div_ceil(32) * 4;
    data.resize(data.len() + (mask_row * side) as usize, 0);
    data
}

#[test]
fn icons_with_embedded_png_and_bitmap_entries_still_decode() {
    let mut encoder_output = Vec::new();
    let image = sample(128);
    IcoEncoder::new(&mut encoder_output)
        .encode_images(&[
            IcoFrame::as_png(image.as_raw(), 128, 128, ExtendedColorType::Rgba8).expect("frame"),
        ])
        .expect("synthetic icon");
    assert_eq!(
        decode_bitmap(&encoder_output)
            .expect("png entry")
            .dimensions(),
        (128, 128)
    );

    let small = bitmap_entry(16);
    let large = bitmap_entry(64);
    let both = ico(&[(16, 16, 32, &small), (64, 64, 32, &large)]);
    let decoded = decode_bitmap(&both).expect("bitmap entry");
    assert_eq!(decoded.dimensions(), (64, 64));
    assert_eq!(decoded.get_pixel(1, 1).0, [20, 80, 160, 255]);
    assert!(normalize_bitmap(&both).is_ok());
}

#[test]
fn the_pixel_cap_applies_to_a_png_inside_an_icon() {
    let png = encode_png(&RgbaImage::new(4_100, 4_100)).expect("synthetic png");
    assert_eq!(
        decode_bitmap(&ico(&[(0, 0, 32, &png)])).map(|_| ()),
        Err(RasterError::TooLarge)
    );
}

#[test]
fn damaged_icon_directories_are_refused() {
    let valid = ico(&[(64, 64, 32, &bitmap_entry(64))]);
    let mut no_entries = valid.clone();
    no_entries[4..6].copy_from_slice(&0_u16.to_le_bytes());
    let mut too_many = valid.clone();
    too_many[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
    let mut past_the_end = valid.clone();
    past_the_end[18..22].copy_from_slice(&u32::MAX.to_le_bytes());
    for bytes in [no_entries, too_many, past_the_end, vec![0, 0, 1, 0]] {
        assert!(decode_bitmap(&bytes).is_err());
    }
}

fn damaged(valid: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    let step = (valid.len() / 64).max(1);
    let truncated = (0..valid.len())
        .step_by(step)
        .map(|length| valid[..length].to_vec());
    let flipped = (0..valid.len()).step_by(step).flat_map(|index| {
        [0x01, 0x80, 0xff].map(|mask| {
            let mut bytes = valid.to_vec();
            bytes[index] ^= mask;
            bytes
        })
    });
    truncated.chain(flipped)
}

#[test]
fn truncated_and_corrupted_bitmaps_never_panic() {
    let mut sources = [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Ico,
    ]
    .map(encoded)
    .to_vec();
    sources.push(ico(&[(64, 64, 32, &bitmap_entry(64))]));
    for source in &sources {
        for bytes in damaged(source) {
            let _ = normalize_bitmap(&bytes);
        }
    }
}
