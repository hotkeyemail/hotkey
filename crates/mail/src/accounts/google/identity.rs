//! Reads the account identity from the ID token returned by the token endpoint.
//!
//! The token arrives directly from Google's token endpoint over validated TLS, so
//! OpenID Connect Core §3.1.3.7 allows checking its claims without verifying the
//! JWT signature. Do not reuse [`verify_id_token`] for a token that came from
//! anywhere else, such as a redirect or another process.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hotkey_engine::account::ExternalIdentity;
use serde::Deserialize;

/// Google issues ID tokens with either spelling of its issuer. Both name the same
/// issuer, so identities are always stored with the canonical one.
const CANONICAL_ISSUER: &str = "https://accounts.google.com";
const ACCEPTED_ISSUERS: [&str; 2] = [CANONICAL_ISSUER, "accounts.google.com"];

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

/// A verified account: who it is and the address to show for it.
pub struct VerifiedAccount {
    pub identity: ExternalIdentity,
    pub email: String,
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
struct Claims {
    iss: String,
    aud: Audience,
    sub: String,
    exp: u64,
    nonce: Option<String>,
    email: Option<String>,
}

/// Checks issuer, audience, expiry and nonce, then extracts the identity.
///
/// `now` is seconds since the Unix epoch, passed in so tests control time.
///
/// # Errors
/// Returns the first failed check. Any failure means the account must not connect.
pub fn verify_id_token(
    id_token: &str,
    client_id: &str,
    expected_nonce: &str,
    now: u64,
) -> Result<VerifiedAccount, IdTokenError> {
    let claims = verify_token_endpoint_claims(id_token, client_id, now)?;
    if claims.nonce.as_deref() != Some(expected_nonce) {
        return Err(IdTokenError::WrongNonce);
    }
    account_from_claims(claims)
}

#[cfg(test)]
pub(super) fn verify_refreshed_identity(
    id_token: &str,
    client_id: &str,
    now: u64,
) -> Result<VerifiedAccount, IdTokenError> {
    account_from_claims(verify_token_endpoint_claims(id_token, client_id, now)?)
}

fn verify_token_endpoint_claims(
    id_token: &str,
    client_id: &str,
    now: u64,
) -> Result<Claims, IdTokenError> {
    let mut parts = id_token.split('.');
    let (Some(_header), Some(payload), Some(_signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(IdTokenError::Malformed);
    };
    let payload = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| IdTokenError::Malformed)?;
    let claims: Claims = serde_json::from_slice(&payload).map_err(|_| IdTokenError::Malformed)?;

    if !ACCEPTED_ISSUERS.contains(&claims.iss.as_str()) {
        return Err(IdTokenError::WrongIssuer);
    }
    if !claims.aud.contains(client_id) {
        return Err(IdTokenError::WrongAudience);
    }
    if claims.exp <= now {
        return Err(IdTokenError::Expired);
    }
    Ok(claims)
}

fn account_from_claims(claims: Claims) -> Result<VerifiedAccount, IdTokenError> {
    let email = claims.email.ok_or(IdTokenError::MissingClaim)?;
    let identity = ExternalIdentity::new(CANONICAL_ISSUER, claims.sub)
        .map_err(|_| IdTokenError::MissingClaim)?;
    Ok(VerifiedAccount { identity, email })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const CLIENT_ID: &str = "client-id.example.invalid";
    const NONCE: &str = "expected-nonce";
    const NOW: u64 = 1_000;

    /// Builds a token whose signature is not checked, matching what is verified.
    pub fn token(claims: &serde_json::Value) -> String {
        let encode = |value: &serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
        format!(
            "{}.{}.signature",
            encode(&json!({"alg": "none"})),
            encode(claims)
        )
    }

    fn valid_claims() -> serde_json::Value {
        json!({
            "iss": "https://accounts.google.com",
            "aud": CLIENT_ID,
            "sub": "subject-1",
            "exp": NOW + 60,
            "nonce": NONCE,
            "email": "person@example.invalid",
        })
    }

    fn verify(claims: &serde_json::Value) -> Result<VerifiedAccount, IdTokenError> {
        verify_id_token(&token(claims), CLIENT_ID, NONCE, NOW)
    }

    #[test]
    fn a_valid_token_yields_the_identity_and_email() -> Result<(), IdTokenError> {
        let account = verify(&valid_claims())?;

        assert_eq!(account.identity.subject(), "subject-1");
        assert_eq!(account.identity.issuer(), CANONICAL_ISSUER);
        assert_eq!(account.email, "person@example.invalid");
        Ok(())
    }

    #[test]
    fn both_google_issuer_spellings_produce_the_same_identity() -> Result<(), IdTokenError> {
        let mut bare = valid_claims();
        bare["iss"] = json!("accounts.google.com");

        assert_eq!(verify(&bare)?.identity, verify(&valid_claims())?.identity);
        Ok(())
    }

    #[test]
    fn the_audience_may_be_a_list_that_includes_this_client() -> Result<(), IdTokenError> {
        let mut claims = valid_claims();
        claims["aud"] = json!(["other.example.invalid", CLIENT_ID]);

        assert!(verify(&claims).is_ok());
        claims["aud"] = json!(["other.example.invalid"]);
        assert_eq!(verify(&claims).err(), Some(IdTokenError::WrongAudience));
        Ok(())
    }

    #[test]
    fn tokens_for_another_issuer_client_or_time_are_rejected() {
        let rejected = |change: fn(&mut serde_json::Value)| {
            let mut claims = valid_claims();
            change(&mut claims);
            verify(&claims).err()
        };

        assert_eq!(
            rejected(|c| c["iss"] = json!("https://evil.example.invalid")),
            Some(IdTokenError::WrongIssuer)
        );
        assert_eq!(
            rejected(|c| c["aud"] = json!("other-client")),
            Some(IdTokenError::WrongAudience)
        );
        assert_eq!(
            rejected(|c| c["exp"] = json!(NOW)),
            Some(IdTokenError::Expired)
        );
        assert_eq!(
            rejected(|c| c["nonce"] = json!("replayed")),
            Some(IdTokenError::WrongNonce)
        );
        assert_eq!(
            rejected(|c| {
                c.as_object_mut().map(|claims| claims.remove("nonce"));
            }),
            Some(IdTokenError::WrongNonce)
        );
    }

    #[test]
    fn a_token_without_an_email_or_subject_is_rejected() {
        let mut no_email = valid_claims();
        no_email
            .as_object_mut()
            .map(|claims| claims.remove("email"));
        let mut empty_subject = valid_claims();
        empty_subject["sub"] = json!("");

        assert_eq!(verify(&no_email).err(), Some(IdTokenError::MissingClaim));
        assert_eq!(
            verify(&empty_subject).err(),
            Some(IdTokenError::MissingClaim)
        );
    }

    #[test]
    fn malformed_tokens_are_rejected_without_panicking() {
        for garbage in ["", "a.b", "a.b.c.d", "a.!!!.c", "a.e30.c"] {
            assert!(
                verify_id_token(garbage, CLIENT_ID, NONCE, NOW).is_err(),
                "{garbage:?}"
            );
        }
    }
}
