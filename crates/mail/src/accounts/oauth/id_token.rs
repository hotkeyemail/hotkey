//! Decoding and the provider-independent checks of an OpenID Connect ID token.
//!
//! The token arrives directly from the provider's token endpoint over validated TLS,
//! so OpenID Connect Core §3.1.3.7 allows checking its claims without verifying the
//! JWT signature. Do not use this for a token that came from anywhere else, such as a
//! redirect or another process. Issuer rules differ per provider and stay with it.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;

/// Why a token was rejected. Never carries token contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdTokenError {
    Malformed,
    WrongIssuer,
    WrongAudience,
    Expired,
    WrongNonce,
    MissingClaim,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    fn contains(&self, client_id: &str) -> bool {
        match self {
            Self::One(audience) => audience == client_id,
            Self::Many(audiences) => audiences.iter().any(|audience| audience == client_id),
        }
    }
}

#[derive(Deserialize)]
pub struct Claims {
    pub iss: String,
    aud: Audience,
    pub sub: String,
    exp: u64,
    nonce: Option<String>,
    pub email: Option<String>,
    pub preferred_username: Option<String>,
    pub tid: Option<String>,
}

impl Claims {
    /// Reads the claims of a compact JWT without checking its signature.
    ///
    /// # Errors
    /// Returns `Malformed` unless the token has three parts and a JSON payload.
    pub fn decode(id_token: &str) -> Result<Self, IdTokenError> {
        let mut parts = id_token.split('.');
        let (Some(_header), Some(payload), Some(_signature), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(IdTokenError::Malformed);
        };
        let payload = URL_SAFE_NO_PAD
            .decode(payload)
            .map_err(|_| IdTokenError::Malformed)?;
        serde_json::from_slice(&payload).map_err(|_| IdTokenError::Malformed)
    }

    /// Checks audience, expiry and nonce. `now` is seconds since the Unix epoch,
    /// passed in so tests control time.
    ///
    /// # Errors
    /// Returns the first failed check.
    pub fn check_audience_expiry_and_nonce(
        &self,
        client_id: &str,
        expected_nonce: &str,
        now: u64,
    ) -> Result<(), IdTokenError> {
        if !self.aud.contains(client_id) {
            return Err(IdTokenError::WrongAudience);
        }
        if self.exp <= now {
            return Err(IdTokenError::Expired);
        }
        if self.nonce.as_deref() != Some(expected_nonce) {
            return Err(IdTokenError::WrongNonce);
        }
        Ok(())
    }
}
