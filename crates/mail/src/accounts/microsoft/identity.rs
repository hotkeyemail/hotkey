//! Reads the Microsoft account identity from the ID token returned by the token
//! endpoint. See [`Claims::decode`] for why its signature is not verified.
//!
//! Personal and work or school accounts share one sign-in. Each ID token's issuer
//! names the tenant (`https://login.microsoftonline.com/{tid}/v2.0`), and the
//! subject is stable per user and application, so the issuer and subject together
//! identify the account without mixing tenants.
use hotkey_engine::account::ExternalIdentity;

use super::super::oauth::id_token::{Claims, IdTokenError};

const ISSUER_PREFIX: &str = "https://login.microsoftonline.com/";
const ISSUER_SUFFIX: &str = "/v2.0";

/// A verified account: who it is and the address to show for it.
pub struct VerifiedAccount {
    pub identity: ExternalIdentity,
    pub email: String,
}

/// Checks issuer, tenant, audience, expiry and nonce, then extracts the identity.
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
    let tenant = claims.tid.as_deref().ok_or(IdTokenError::MissingClaim)?;
    if claims.iss != format!("{ISSUER_PREFIX}{tenant}{ISSUER_SUFFIX}") {
        return Err(IdTokenError::WrongIssuer);
    }
    claims.check_audience_expiry_and_nonce(client_id, expected_nonce, now)?;
    let email = claims
        .email
        .as_deref()
        .or(claims.preferred_username.as_deref())
        .filter(|address| address.contains('@'))
        .ok_or(IdTokenError::MissingClaim)?
        .to_owned();
    let identity =
        ExternalIdentity::new(claims.iss, claims.sub).map_err(|_| IdTokenError::MissingClaim)?;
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
    const TENANT: &str = "tenant-1";

    fn token(claims: &serde_json::Value) -> String {
        let encode = |value: &serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
        format!(
            "{}.{}.signature",
            encode(&json!({"alg": "none"})),
            encode(claims)
        )
    }

    fn valid_claims() -> serde_json::Value {
        json!({
            "iss": format!("{ISSUER_PREFIX}{TENANT}{ISSUER_SUFFIX}"),
            "tid": TENANT,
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
    fn a_valid_token_yields_a_tenant_scoped_identity_and_email() -> Result<(), IdTokenError> {
        let account = verify(&valid_claims())?;

        assert_eq!(account.identity.subject(), "subject-1");
        assert_eq!(
            account.identity.issuer(),
            "https://login.microsoftonline.com/tenant-1/v2.0"
        );
        assert_eq!(account.email, "person@example.invalid");
        Ok(())
    }

    #[test]
    fn the_same_subject_in_another_tenant_is_another_account() -> Result<(), IdTokenError> {
        let mut other = valid_claims();
        other["tid"] = json!("tenant-2");
        other["iss"] = json!("https://login.microsoftonline.com/tenant-2/v2.0");

        assert_ne!(verify(&valid_claims())?.identity, verify(&other)?.identity);
        Ok(())
    }

    #[test]
    fn the_preferred_username_stands_in_for_a_missing_email() -> Result<(), IdTokenError> {
        let mut claims = valid_claims();
        claims.as_object_mut().map(|object| object.remove("email"));
        claims["preferred_username"] = json!("work@example.invalid");

        assert_eq!(verify(&claims)?.email, "work@example.invalid");
        Ok(())
    }

    #[test]
    fn tokens_for_another_issuer_tenant_client_or_time_are_rejected() {
        let rejected = |change: fn(&mut serde_json::Value)| {
            let mut claims = valid_claims();
            change(&mut claims);
            verify(&claims).err()
        };

        assert_eq!(
            rejected(|c| c["iss"] = json!("https://evil.example.invalid/tenant-1/v2.0")),
            Some(IdTokenError::WrongIssuer)
        );
        assert_eq!(
            rejected(|c| c["tid"] = json!("tenant-2")),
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
    }

    #[test]
    fn a_token_without_a_tenant_address_or_subject_is_rejected() {
        let missing = |change: fn(&mut serde_json::Value)| {
            let mut claims = valid_claims();
            change(&mut claims);
            verify(&claims).err()
        };

        assert_eq!(
            missing(|c| {
                c.as_object_mut().map(|object| object.remove("tid"));
            }),
            Some(IdTokenError::MissingClaim)
        );
        assert_eq!(
            missing(|c| {
                c.as_object_mut().map(|object| object.remove("email"));
            }),
            Some(IdTokenError::MissingClaim)
        );
        assert_eq!(
            missing(|c| c["email"] = json!("not-an-address")),
            Some(IdTokenError::MissingClaim)
        );
        assert_eq!(
            missing(|c| c["sub"] = json!("")),
            Some(IdTokenError::MissingClaim)
        );
    }
}
