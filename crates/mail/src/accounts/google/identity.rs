//! Reads the Google account identity from the ID token returned by the token endpoint.
//! See [`Claims::decode`] for why its signature is not verified.
use hotkey_engine::account::ExternalIdentity;

use super::super::oauth::id_token::{Claims, IdTokenError};

/// Google issues ID tokens with either spelling of its issuer. Both name the same
/// issuer, so identities are always stored with the canonical one.
const CANONICAL_ISSUER: &str = "https://accounts.google.com";
const ACCEPTED_ISSUERS: [&str; 2] = [CANONICAL_ISSUER, "accounts.google.com"];

/// A verified account: who it is and the address to show for it.
pub struct VerifiedAccount {
    pub identity: ExternalIdentity,
    pub email: String,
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
    let claims = Claims::decode(id_token)?;
    if !ACCEPTED_ISSUERS.contains(&claims.iss.as_str()) {
        return Err(IdTokenError::WrongIssuer);
    }
    claims.check_audience_expiry_and_nonce(client_id, expected_nonce, now)?;
    let email = claims.email.ok_or(IdTokenError::MissingClaim)?;
    let identity = ExternalIdentity::new(CANONICAL_ISSUER, claims.sub)
        .map_err(|_| IdTokenError::MissingClaim)?;
    Ok(VerifiedAccount { identity, email })
}

#[cfg(test)]
mod tests {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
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
