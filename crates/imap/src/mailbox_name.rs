const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+,";

pub(crate) fn display_name(wire_name: &str) -> String {
    decode(wire_name).unwrap_or_else(|| wire_name.to_owned())
}

pub(crate) fn wire_name(name: &str) -> String {
    let mut wire = String::with_capacity(name.len());
    let mut run = Vec::new();
    for character in name.chars() {
        if ('\u{20}'..='\u{7e}').contains(&character) {
            flush(&mut run, &mut wire);
            if character == '&' {
                wire.push_str("&-");
            } else {
                wire.push(character);
            }
        } else {
            let mut units = [0_u16; 2];
            for unit in character.encode_utf16(&mut units) {
                run.extend_from_slice(&unit.to_be_bytes());
            }
        }
    }
    flush(&mut run, &mut wire);
    wire
}

fn flush(run: &mut Vec<u8>, wire: &mut String) {
    if run.is_empty() {
        return;
    }
    wire.push('&');
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    for byte in run.drain(..) {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 6 {
            bits -= 6;
            wire.push(ALPHABET[((buffer >> bits) & 0x3F) as usize] as char);
        }
    }
    if bits > 0 {
        wire.push(ALPHABET[((buffer << (6 - bits)) & 0x3F) as usize] as char);
    }
    wire.push('-');
}

fn decode(wire_name: &str) -> Option<String> {
    let mut decoded = String::with_capacity(wire_name.len());
    let mut rest = wire_name;
    while let Some((plain, shifted)) = rest.split_once('&') {
        decoded.push_str(plain);
        let (encoded, after) = shifted.split_once('-')?;
        if encoded.is_empty() {
            decoded.push('&');
        } else {
            decoded.push_str(&decode_run(encoded)?);
        }
        rest = after;
    }
    decoded.push_str(rest);
    Some(decoded)
}

fn decode_run(encoded: &str) -> Option<String> {
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    let mut units = Vec::new();
    for byte in encoded.bytes() {
        let value = ALPHABET.iter().position(|&symbol| symbol == byte)?;
        buffer = (buffer << 6) | u32::try_from(value).ok()?;
        bits += 6;
        if bits >= 16 {
            bits -= 16;
            units.push(u16::try_from((buffer >> bits) & 0xFFFF).ok()?);
        }
    }
    if bits >= 6 || buffer & ((1 << bits) - 1) != 0 {
        return None;
    }
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::{display_name, wire_name};

    #[test]
    fn decodes_modified_utf7_names() {
        assert_eq!(display_name("Entw&APw-rfe"), "Entwürfe");
        assert_eq!(display_name("&U,BTFw-/&ZeVnLIqe-"), "台北/日本語");
        assert_eq!(display_name("R&-D"), "R&D");
        assert_eq!(display_name("&2D3eAA-"), "😀");
    }

    #[test]
    fn keeps_plain_and_malformed_names_as_sent() {
        for name in ["INBOX", "Entwürfe", "broken&APw", "bad&!!-", "short&A-"] {
            assert_eq!(display_name(name), name);
        }
    }

    #[test]
    fn encodes_names_for_the_server() {
        assert_eq!(wire_name("INBOX"), "INBOX");
        assert_eq!(wire_name("R&D"), "R&-D");
        assert_eq!(wire_name("Entwürfe"), "Entw&APw-rfe");
        assert_eq!(wire_name("台北/日本語"), "&U,BTFw-/&ZeVnLIqe-");
        assert_eq!(wire_name("😀"), "&2D3eAA-");
    }

    #[test]
    fn round_trips_wire_names() {
        for name in [
            "Archive",
            "Receipts/2026",
            "R&D",
            "Entwürfe",
            "台北/日本語",
            "😀",
        ] {
            assert_eq!(display_name(&wire_name(name)), name);
        }
    }
}
