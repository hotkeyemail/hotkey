const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+,";

pub(crate) fn display_name(wire_name: &str) -> String {
    decode(wire_name).unwrap_or_else(|| wire_name.to_owned())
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
    use super::display_name;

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
}
