//! Peak memory while decoding a compressed color profile hidden in an icon.
//!
//! This stays in its own test binary so other tests do not raise the process peak.
#![cfg(target_os = "linux")]

use glyphs::raster::normalize_site_icon;

const PROFILE_BYTES: usize = 600 * 1024 * 1024;
const PEAK_LIMIT_KIB: u64 = 300 * 1024;

fn zlib_zeros(length: usize) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let (mut bits, mut used) = (0_u32, 0_u32);
    let mut push = |value: u32, width: u32| {
        bits |= value << used;
        used += width;
        while used >= 8 {
            out.push((bits & 0xff) as u8);
            bits >>= 8;
            used -= 8;
        }
    };
    push(0b011, 3);
    push(0x0c, 8);
    let runs = (length - 1) / 258;
    for _ in 0..runs {
        push(0b1010_0011, 8);
        push(0, 5);
    }
    for _ in 0..(length - 1) % 258 {
        push(0x0c, 8);
    }
    push(0, 7);
    push(0, 7);
    let adler = (u32::try_from(length % 65_521).expect("remainder") << 16) | 1;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0_u32, |mut crc, byte| {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 * (crc & 1));
        }
        crc
    })
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let length = u32::try_from(data.len()).expect("small chunk");
    let body = [kind.as_slice(), data].concat();
    [
        length.to_be_bytes().as_slice(),
        &body,
        &crc32(&body).to_be_bytes(),
    ]
    .concat()
}

fn icon_with_a_profile_bomb() -> Vec<u8> {
    let header = [0, 0, 0, 64, 0, 0, 0, 64, 8, 6, 0, 0, 0];
    let profile = [b"p\0\0".as_slice(), &zlib_zeros(PROFILE_BYTES)].concat();
    let png = [
        b"\x89PNG\r\n\x1a\n".as_slice(),
        &chunk(b"IHDR", &header),
        &chunk(b"iCCP", &profile),
        &chunk(b"IDAT", &zlib_zeros(64 * (1 + 64 * 4))),
        &chunk(b"IEND", &[]),
    ]
    .concat();
    let size = u32::try_from(png.len()).expect("small png");
    [
        [0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0].as_slice(),
        &size.to_le_bytes(),
        &22_u32.to_le_bytes(),
        &png,
    ]
    .concat()
}

fn peak_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .expect("process status")
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.split_whitespace().next())
        .and_then(|value| value.parse().ok())
        .expect("peak resident size")
}

#[test]
fn a_profile_bomb_inside_an_icon_stays_within_the_decode_limit() {
    let icon = icon_with_a_profile_bomb();
    let _ = normalize_site_icon(&icon);
    let peak = peak_kib();
    assert!(peak < PEAK_LIMIT_KIB, "peak was {peak} KiB");
}
