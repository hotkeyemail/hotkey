//! Unguessable values for the authorization flow: PKCE, `state` and `nonce`.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

/// 32 random bytes encode to 43 characters, the minimum RFC 7636 verifier length.
const RANDOM_BYTES: usize = 32;

/// The operating system could not supply randomness. The flow must not continue
/// with predictable values.
#[derive(Debug)]
pub struct RandomnessUnavailable;

/// A PKCE pair. The challenge goes in the browser URL; the verifier stays in memory
/// until the code exchange proves this app started the flow.
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

pub fn random_token() -> Result<String, RandomnessUnavailable> {
    let mut bytes = [0_u8; RANDOM_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| RandomnessUnavailable)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub fn pkce() -> Result<Pkce, RandomnessUnavailable> {
    let verifier = random_token()?;
    let challenge = challenge_for(&verifier);
    Ok(Pkce {
        verifier,
        challenge,
    })
}

/// The `S256` transform: base64url of the SHA-256 of the verifier.
pub fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_matches_the_rfc_7636_example() {
        // RFC 7636 appendix B.
        assert_eq!(
            challenge_for("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn tokens_are_unique_and_url_safe() -> Result<(), RandomnessUnavailable> {
        let first = random_token()?;
        let second = random_token()?;

        assert_ne!(first, second);
        assert_eq!(first.len(), 43);
        assert!(
            first
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        );
        Ok(())
    }

    #[test]
    fn a_generated_pair_is_consistent() -> Result<(), RandomnessUnavailable> {
        let pair = pkce()?;

        assert_eq!(pair.challenge, challenge_for(&pair.verifier));
        Ok(())
    }
}
