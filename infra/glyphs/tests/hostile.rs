//! Oversized and malformed images, SVG and HTML.

use std::io::Cursor;

use glyphs::raster::{RasterError, decode_bitmap, encode_png, normalize_site_icon};
use glyphs::{site, svg};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, ImageFormat, Rgba, RgbaImage};
use url::Url;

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
    assert!(normalize_site_icon(&both).is_ok());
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
            let _ = normalize_site_icon(&bytes);
        }
    }
}

const LOGO_HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps" viewBox="0 0 100 100">"#;

#[test]
fn dashed_strokes_are_refused_because_their_render_cost_is_unbounded() {
    for body in [
        r##"<path d="M0 50H99999" stroke="#000" stroke-dasharray=".1"/>"##,
        r##"<g stroke-dasharray="1 1"><path d="M0 50H99999" stroke="#000"/></g>"##,
    ] {
        let source = format!("{LOGO_HEAD}{body}</svg>");
        assert!(svg::rasterize(source.as_bytes()).is_err(), "{body}");
    }
    let solid = format!(
        r##"{LOGO_HEAD}<path d="M0 50H100" stroke="#000" stroke-dasharray="none"/></svg>"##
    );
    assert!(svg::rasterize(solid.as_bytes()).is_ok());
}

#[test]
fn truncated_corrupted_and_deeply_nested_svg_never_panics() {
    let source = format!(
        r##"{LOGO_HEAD}<defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs><g transform="scale(1)"><path d="M1 1C2 3 4 5 6 7Z" fill="url(#g)"/></g></svg>"##
    );
    for bytes in damaged(source.as_bytes()) {
        let _ = svg::rasterize(&bytes);
    }
    for depth in [1_000, 4_900, 10_500] {
        let nested = format!(
            "{LOGO_HEAD}{}</svg>",
            "<g>".repeat(depth) + &"</g>".repeat(depth)
        );
        assert!(svg::rasterize(nested.as_bytes()).is_err());
        let unclosed = format!("{LOGO_HEAD}{}", "<g>".repeat(depth));
        assert!(svg::rasterize(unclosed.as_bytes()).is_err());
    }
}

fn page() -> Url {
    Url::parse("https://www.example.com/start/").expect("synthetic url")
}

#[test]
fn a_huge_base_href_is_not_copied_into_every_candidate() {
    let mut html = format!(
        r#"<base href="https://cdn.example.net/{}/">"#,
        "a".repeat(128 * 1024)
    );
    for index in 0..4_000 {
        html.push_str(&format!("<link rel=icon href={index}>"));
    }
    let candidates = site::candidates(html.as_bytes(), &page());
    assert_eq!(candidates[0].as_str(), "https://www.example.com/start/0");
    assert!(candidates.iter().all(|url| url.as_str().len() <= 2_048));
}

#[test]
fn an_overlong_page_url_is_shortened_before_links_are_joined_to_it() {
    let long = "a".repeat(16_000);
    for (address, expected) in [
        (
            format!("https://brand.com/dir/page?{long}"),
            "https://brand.com/dir/icon.png",
        ),
        (
            format!("https://brand.com/{long}/page"),
            "https://brand.com/icon.png",
        ),
    ] {
        let address = Url::parse(&address).expect("synthetic url");
        let candidates = site::candidates(b"<link rel=icon href=icon.png>", &address);
        assert_eq!(candidates[0].as_str(), expected);
        assert!(candidates.iter().all(|url| url.as_str().len() <= 2_048));
    }
}

#[test]
fn overlong_links_are_skipped_in_favor_of_usable_ones() {
    let long = "a".repeat(4_096);
    let html = format!(r#"<link rel=icon sizes=512x512 href=/{long}><link rel=icon href=/ok.png>"#);
    let candidates = site::candidates(html.as_bytes(), &page());
    assert_eq!(candidates[0].path(), "/ok.png");
}

#[test]
fn malformed_and_oversized_html_never_panics_and_stays_bounded() {
    let mut attributes = String::from("<link");
    for index in 0..40_000 {
        attributes.push_str(&format!(" a{index}"));
    }
    for html in [
        attributes.into_bytes(),
        vec![b'<'; 256 * 1024],
        "<!--".repeat(60_000).into_bytes(),
        "<link rel=icon href='".repeat(10_000).into_bytes(),
        (0..=255_u8).cycle().take(256 * 1024).collect(),
    ] {
        assert!(site::candidates(&html, &page()).len() <= site::MAX_CANDIDATES);
    }
}
