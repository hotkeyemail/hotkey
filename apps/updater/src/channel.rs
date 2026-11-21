use std::fmt;
use std::str::FromStr;

const MAX_LEN: usize = 32;

/// A release stream such as `stable` or `nightly`: a lowercase ASCII letter followed by
/// lowercase letters, digits or hyphens, at most 32 characters.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Channel(String);

/// The text is not a valid channel name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChannelError;

impl fmt::Display for ChannelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("channel must be a lowercase word of at most 32 characters")
    }
}

impl std::error::Error for ChannelError {}

impl Channel {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Channel {
    type Err = ChannelError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut bytes = text.bytes();
        let starts_with_letter = bytes.next().is_some_and(|byte| byte.is_ascii_lowercase());
        let rest_is_valid =
            bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if text.len() > MAX_LEN || !starts_with_letter || !rest_is_valid {
            return Err(ChannelError);
        }
        Ok(Self(text.to_owned()))
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Channel, MAX_LEN};

    #[test]
    fn accepts_lowercase_names() {
        for text in ["stable", "beta", "nightly-2", "a"] {
            assert_eq!(
                text.parse::<Channel>()
                    .expect("synthetic channel is valid")
                    .as_str(),
                text
            );
        }
    }

    #[test]
    fn rejects_other_text() {
        let too_long = "a".repeat(MAX_LEN + 1);
        for text in [
            "", "Stable", "2fast", "-beta", "be ta", "be/ta", "bétà", &too_long,
        ] {
            assert!(text.parse::<Channel>().is_err(), "accepted {text:?}");
        }
        assert!("a".repeat(MAX_LEN).parse::<Channel>().is_ok());
    }
}
