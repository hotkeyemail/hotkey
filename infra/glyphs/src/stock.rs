//! Recognizes the stock icon of a website platform, which names the platform and not the sender.

use image::RgbaImage;
use image::imageops::{self, FilterType};

const GRID_COLUMNS: u32 = 9;
const GRID_ROWS: u32 = 8;
const MAX_DISTANCE: u32 = 6;

const PLATFORM_ICONS: &[u64] = &[0x30f0_e0e8_d4d4_f030];

fn fingerprint(tile: &RgbaImage) -> u64 {
    let grid = imageops::resize(tile, GRID_COLUMNS, GRID_ROWS, FilterType::Triangle);
    let brightness = |column: u32, row: u32| {
        let pixel = grid.get_pixel(column, row);
        u32::from(pixel[0]) * 299 + u32::from(pixel[1]) * 587 + u32::from(pixel[2]) * 114
    };
    let mut bits = 0_u64;
    for row in 0..GRID_ROWS {
        for column in 0..GRID_COLUMNS - 1 {
            bits = (bits << 1) | u64::from(brightness(column, row) > brightness(column + 1, row));
        }
    }
    bits
}

/// Whether the tile is a known platform icon, in either polarity of light and dark.
pub(crate) fn is_platform_icon(tile: &RgbaImage) -> bool {
    resembles(tile, PLATFORM_ICONS)
}

fn resembles(tile: &RgbaImage, icons: &[u64]) -> bool {
    let hash = fingerprint(tile);
    icons.iter().any(|known| {
        (hash ^ known).count_ones() <= MAX_DISTANCE || (hash ^ !known).count_ones() <= MAX_DISTANCE
    })
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::{fingerprint, resembles};

    fn disc_with_bar(background: Rgba<u8>, ink: Rgba<u8>) -> RgbaImage {
        RgbaImage::from_fn(128, 128, |x, y| {
            let distance = f64::from(x as i32 - 64).hypot(f64::from(y as i32 - 64));
            let ring = (46.0..56.0).contains(&distance);
            let bar = (50..78).contains(&x) && (30..100).contains(&y);
            if ring || bar { ink } else { background }
        })
    }

    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const GRAY: Rgba<u8> = Rgba([70, 70, 70, 255]);
    const BLUE: Rgba<u8> = Rgba([33, 117, 155, 255]);

    #[test]
    fn a_known_icon_matches_whatever_its_colours() {
        let known = [fingerprint(&disc_with_bar(WHITE, GRAY))];
        assert!(resembles(&disc_with_bar(WHITE, BLUE), &known));
        assert!(resembles(&disc_with_bar(BLUE, WHITE), &known));
    }

    #[test]
    fn a_different_shape_does_not_match() {
        let known = [fingerprint(&disc_with_bar(WHITE, GRAY))];
        let square = RgbaImage::from_fn(128, 128, |x, y| {
            if (30..98).contains(&x) && (30..98).contains(&y) {
                GRAY
            } else {
                WHITE
            }
        });
        assert!(!resembles(&square, &known));
        assert!(!resembles(&RgbaImage::from_pixel(128, 128, WHITE), &known));
    }
}
