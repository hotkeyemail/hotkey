//! The raw copy of a downloaded message, kept compressed beside its parsed fields so
//! parser fixes and export stay possible (docs/storage-design.md, "Raw MIME").
//!
//! - A message up to [`KEEP_LIMIT`] bytes keeps a zlib-compressed copy.
//! - A larger one keeps only its parsed fields and is marked `raw_partial`; its
//!   attachments are fetched on demand, and keeping one offline completes the copy.
//!
//! Decompression is bounded: the stored size is checked on the way in and out, so a
//! damaged or tampered database cannot make the engine allocate without bound.
use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

/// A message larger than this keeps no raw copy until it is completed on demand.
pub(crate) const KEEP_LIMIT: usize = 2 * 1024 * 1024;
/// The largest raw copy that is ever stored or expanded, which bounds memory when a
/// copy is completed on demand or read back.
pub(crate) const MAX_RAW_BYTES: usize = 64 * 1024 * 1024;
/// The name stored beside the bytes, so another encoding can be added later.
pub(crate) const ENCODING: &str = "zlib";
/// Level 6 is the zlib default; see docs/storage-design.md for the measured trade-off.
const LEVEL: u32 = 6;

/// Why a stored copy could not be read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RawError {
    /// The bytes are not a valid compressed copy of the size recorded for them.
    Corrupt,
    /// The recorded size is beyond [`MAX_RAW_BYTES`].
    TooLarge,
}

/// What is kept of one downloaded message.
pub(crate) enum RawCopy {
    /// The message was too large to keep, or is not available as a whole.
    Partial,
    Stored(CompressedRaw),
}

/// A compressed raw message and its size before compression.
pub(crate) struct CompressedRaw {
    pub(crate) bytes: Vec<u8>,
    pub(crate) raw_size: usize,
}

impl RawCopy {
    /// Compresses `raw` when it is small enough to keep; otherwise only marks it.
    /// CPU work: call from a blocking task.
    pub(crate) fn of(raw: &[u8]) -> Self {
        if raw.len() > KEEP_LIMIT {
            return Self::Partial;
        }
        compress(raw).map_or(Self::Partial, Self::Stored)
    }
}

impl RawCopy {
    /// Like [`RawCopy::of`] for a copy completed on demand, which may be as large as
    /// [`MAX_RAW_BYTES`].
    pub(crate) fn of_complete(raw: &[u8]) -> Self {
        if raw.len() > MAX_RAW_BYTES {
            return Self::Partial;
        }
        compress(raw).map_or(Self::Partial, Self::Stored)
    }
}

fn compress(raw: &[u8]) -> Option<CompressedRaw> {
    let mut encoder = ZlibEncoder::new(Vec::with_capacity(raw.len() / 3), Compression::new(LEVEL));
    encoder.write_all(raw).ok()?;
    Some(CompressedRaw {
        bytes: encoder.finish().ok()?,
        raw_size: raw.len(),
    })
}

/// Expands a stored copy. The result is exactly `raw_size` bytes, or this fails.
pub(crate) fn expand(bytes: &[u8], raw_size: usize) -> Result<Vec<u8>, RawError> {
    if raw_size > MAX_RAW_BYTES {
        return Err(RawError::TooLarge);
    }
    let mut expanded = Vec::with_capacity(raw_size);
    // One byte more than expected shows a copy that expands past what was recorded
    // without reading all of it.
    let limit = u64::try_from(raw_size)
        .map_err(|_| RawError::TooLarge)?
        .saturating_add(1);
    ZlibDecoder::new(bytes)
        .take(limit)
        .read_to_end(&mut expanded)
        .map_err(|_| RawError::Corrupt)?;
    if expanded.len() == raw_size {
        Ok(expanded)
    } else {
        Err(RawError::Corrupt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(copy: RawCopy) -> Option<CompressedRaw> {
        match copy {
            RawCopy::Stored(stored) => Some(stored),
            RawCopy::Partial => None,
        }
    }

    #[test]
    fn plain_text_html_and_binary_round_trip() {
        let text = b"Subject: Hi\r\n\r\nHello there. ".repeat(50);
        let html = format!("<html>{}</html>", "<p>Newsletter</p>".repeat(400)).into_bytes();
        let binary: Vec<u8> = (0..20_000_u32)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        for original in [text, html, binary, Vec::new()] {
            let copy = stored(RawCopy::of(&original)).expect("small enough to keep");
            assert_eq!(copy.raw_size, original.len());
            assert_eq!(expand(&copy.bytes, copy.raw_size), Ok(original));
        }
    }

    #[test]
    fn text_compresses() {
        let raw =
            b"From: a@example.test\r\nSubject: Report\r\n\r\nThe quarterly report. ".repeat(200);
        let copy = stored(RawCopy::of(&raw)).expect("kept");
        assert!(copy.bytes.len() * 3 < raw.len());
    }

    #[test]
    fn a_message_over_the_limit_keeps_no_raw_copy() {
        let large = vec![b'x'; KEEP_LIMIT + 1];
        assert!(matches!(RawCopy::of(&large), RawCopy::Partial));
    }

    #[test]
    fn corrupt_truncated_and_oversized_copies_are_errors_never_panics() {
        let raw = b"abcdefghij".repeat(100);
        let copy = stored(RawCopy::of(&raw)).expect("kept");
        let mut damaged = copy.bytes.clone();
        let middle = damaged.len() / 2;
        damaged[middle] ^= 0xff;
        assert_eq!(expand(&damaged, copy.raw_size), Err(RawError::Corrupt));
        let truncated = &copy.bytes[..copy.bytes.len() - 4];
        assert_eq!(expand(truncated, copy.raw_size), Err(RawError::Corrupt));
        assert_eq!(
            expand(&copy.bytes, copy.raw_size - 1),
            Err(RawError::Corrupt)
        );
        assert_eq!(
            expand(&copy.bytes, copy.raw_size + 1),
            Err(RawError::Corrupt)
        );
        assert_eq!(
            expand(&copy.bytes, MAX_RAW_BYTES + 1),
            Err(RawError::TooLarge)
        );
        assert_eq!(expand(b"not compressed", 14), Err(RawError::Corrupt));
    }

    #[test]
    fn a_copy_cannot_expand_past_its_recorded_size() {
        // 4 MiB of zeros compresses to a few kilobytes: a tiny blob that would
        // expand far beyond the size recorded for it.
        let bomb = compress(&vec![0_u8; 4 * 1024 * 1024]).expect("kept");
        assert!(bomb.bytes.len() < 10_000);
        assert_eq!(expand(&bomb.bytes, 1024), Err(RawError::Corrupt));
    }

    /// A deterministic pseudo-random generator, so the corpus is the same every run.
    fn next(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *state >> 33
    }

    /// Opt-in measurement behind the numbers in docs/storage-design.md. Synthetic
    /// data only: prose from a 3,000-word vocabulary with a skewed choice of words,
    /// HTML with varied attributes, and base64 of random bytes (an attachment).
    #[test]
    #[ignore = "measurement, not a check"]
    fn measure_compression() {
        use std::time::Instant;
        let mut state = 7_u64;
        let vocabulary: Vec<String> = (0..3_000)
            .map(|_| {
                let length = 2 + next(&mut state) % 9;
                (0..length)
                    .map(|_| char::from(b'a' + u8::try_from(next(&mut state) % 26).unwrap_or(0)))
                    .collect()
            })
            .collect();
        let word = |state: &mut u64| {
            // Skewed toward the front of the vocabulary, as natural language is.
            let a = next(state) % 3_000;
            let b = next(state) % 3_000;
            vocabulary[usize::try_from(a.min(b)).unwrap_or(0)].clone()
        };
        let prose: String = (0..400_000)
            .map(|_| word(&mut state))
            .collect::<Vec<_>>()
            .join(" ");
        let html: String = (0..12_000)
            .map(|_| {
                format!(
                    "<tr><td style=\"color:#{:06x};padding:{}px\"><a href=\"https://example.test/{}?id={}\">{}</a></td></tr>",
                    next(&mut state) % 0xff_ffff,
                    next(&mut state) % 40,
                    word(&mut state),
                    next(&mut state) % 1_000_000,
                    word(&mut state)
                )
            })
            .collect();
        let random: Vec<u8> = (0..1_500_000)
            .map(|_| u8::try_from(next(&mut state) % 256).unwrap_or(0))
            .collect();
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut base64 = Vec::new();
        for (index, byte) in random.iter().enumerate() {
            base64.push(alphabet[usize::from(*byte) % 64]);
            if index % 76 == 75 {
                base64.extend_from_slice(b"\r\n");
            }
        }
        for (name, raw) in [
            ("prose", prose.as_bytes()),
            ("html", html.as_bytes()),
            ("base64 attachment", base64.as_slice()),
        ] {
            let raw = &raw[..raw.len().min(KEEP_LIMIT)];
            for level in [1, 6] {
                let started = Instant::now();
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(level));
                encoder.write_all(raw).expect("write");
                let packed = encoder.finish().expect("finish");
                let compress_ms = started.elapsed().as_secs_f64() * 1000.0;
                let started = Instant::now();
                let unpacked = expand(&packed, raw.len()).expect("expand");
                let expand_ms = started.elapsed().as_secs_f64() * 1000.0;
                assert_eq!(unpacked, raw);
                println!(
                    "{name} level {level}: {} -> {} bytes ({:.1}%), compress {compress_ms:.1} ms, expand {expand_ms:.1} ms",
                    raw.len(),
                    packed.len(),
                    packed.len() as f64 * 100.0 / raw.len() as f64
                );
            }
        }
    }
}
