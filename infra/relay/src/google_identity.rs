use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hotkey_relay::Mailbox;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;

const GOOGLE_KEYS_URL: &str = "https://www.googleapis.com/oauth2/v3/certs";
const GOOGLE_ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];
const MAX_TOKEN_BYTES: usize = 8192;
const MAX_KEY_RESPONSE_BYTES: u64 = 32 * 1024;
const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(30);
const MAX_KEY_LIFETIME: Duration = Duration::from_secs(3600);

#[derive(Debug)]
pub(crate) enum VerifyError {
    InvalidToken,
    KeysUnavailable,
}

pub(crate) struct VerifiedMailbox {
    pub(crate) mailbox: Mailbox,
    pub(crate) expires_at: Instant,
}

pub(crate) struct GoogleIdentity {
    client_id: String,
    agent: ureq::Agent,
    keys: KeyCache,
}

impl GoogleIdentity {
    pub(crate) fn new(client_id: String) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .https_only(true)
            .max_redirects(0)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .build()
            .into();
        Self {
            client_id,
            agent,
            keys: KeyCache::default(),
        }
    }

    pub(crate) fn verify(&self, token: &str) -> Result<VerifiedMailbox, VerifyError> {
        self.verify_with(token, Instant::now(), || self.fetch_keys())
    }

    fn verify_with(
        &self,
        token: &str,
        now: Instant,
        fetch: impl FnOnce() -> Result<KeySet, VerifyError>,
    ) -> Result<VerifiedMailbox, VerifyError> {
        if token.len() > MAX_TOKEN_BYTES {
            return Err(VerifyError::InvalidToken);
        }
        let header = decode_header(token).map_err(|_| VerifyError::InvalidToken)?;
        if header.alg != Algorithm::RS256 {
            return Err(VerifyError::InvalidToken);
        }
        let key_id = header
            .kid
            .filter(|kid| !kid.is_empty() && kid.len() <= 128)
            .ok_or(VerifyError::InvalidToken)?;
        let key = self.keys.lookup(&key_id, now, fetch)?;
        self.verify_claims(token, &key)
    }

    fn verify_claims(
        &self,
        token: &str,
        key: &DecodingKey,
    ) -> Result<VerifiedMailbox, VerifyError> {
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[&self.client_id]);
        validation.set_issuer(&GOOGLE_ISSUERS);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.leeway = 0;
        validation.validate_nbf = true;
        let claims = decode::<Claims>(token, key, &validation)
            .map_err(|_| VerifyError::InvalidToken)?
            .claims;
        if claims.sub.is_empty()
            || claims.aud != self.client_id
            || claims
                .azp
                .as_ref()
                .is_some_and(|party| party != &self.client_id)
            || !claims.email_verified
        {
            return Err(VerifyError::InvalidToken);
        }
        let (_, domain) = claims
            .email
            .split_once('@')
            .ok_or(VerifyError::InvalidToken)?;
        if !domain.eq_ignore_ascii_case("gmail.com")
            && !claims.hd.is_some_and(|domain| !domain.is_empty())
        {
            return Err(VerifyError::InvalidToken);
        }
        let mailbox = Mailbox::parse(&claims.email).ok_or(VerifyError::InvalidToken)?;
        let checked_at = Instant::now();
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| VerifyError::KeysUnavailable)?;
        let lifetime = Duration::from_secs(claims.exp)
            .checked_sub(since_epoch)
            .filter(|lifetime| !lifetime.is_zero())
            .ok_or(VerifyError::InvalidToken)?;
        Ok(VerifiedMailbox {
            mailbox,
            expires_at: checked_at + lifetime.min(Duration::from_secs(3600)),
        })
    }

    fn fetch_keys(&self) -> Result<KeySet, VerifyError> {
        let mut response = self
            .agent
            .get(GOOGLE_KEYS_URL)
            .call()
            .map_err(|_| VerifyError::KeysUnavailable)?;
        if !response.status().is_success() {
            return Err(VerifyError::KeysUnavailable);
        }
        let lifetime = key_lifetime(response.headers());
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_KEY_RESPONSE_BYTES)
            .read_to_string()
            .map_err(|_| VerifyError::KeysUnavailable)?;
        KeySet::parse(&body, Instant::now(), lifetime)
    }
}

fn key_lifetime(headers: &ureq::http::HeaderMap) -> Duration {
    let max_age = headers
        .get("cache-control")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| {
            value
                .split(',')
                .find_map(|directive| directive.trim().strip_prefix("max-age="))
        })
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let age = headers
        .get("age")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    Duration::from_secs(max_age.saturating_sub(age)).min(MAX_KEY_LIFETIME)
}

#[derive(Deserialize)]
struct Claims {
    aud: String,
    sub: String,
    azp: Option<String>,
    exp: u64,
    email: String,
    email_verified: bool,
    hd: Option<String>,
}

#[derive(Default)]
struct KeyCache {
    state: Mutex<CacheState>,
}

#[derive(Default)]
struct CacheState {
    current: Option<KeySet>,
    next_refresh: Option<Instant>,
}

impl KeyCache {
    fn lookup(
        &self,
        key_id: &str,
        now: Instant,
        fetch: impl FnOnce() -> Result<KeySet, VerifyError>,
    ) -> Result<DecodingKey, VerifyError> {
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| VerifyError::KeysUnavailable)?;
            let fresh = state.current.as_ref().filter(|keys| keys.expires_at > now);
            if let Some(key) = fresh.and_then(|keys| keys.keys.get(key_id)) {
                return Ok(key.clone());
            }
            if state.next_refresh.is_some_and(|next| now < next) {
                return Err(if fresh.is_some() {
                    VerifyError::InvalidToken
                } else {
                    VerifyError::KeysUnavailable
                });
            }
            state.next_refresh = Some(now + MIN_REFRESH_INTERVAL);
        }
        let keys = fetch()?;
        let key = keys.keys.get(key_id).cloned();
        let mut state = self
            .state
            .lock()
            .map_err(|_| VerifyError::KeysUnavailable)?;
        if keys.reusable {
            state.next_refresh = state.next_refresh.map(|next| next.min(keys.expires_at));
        }
        state.current = Some(keys);
        drop(state);
        key.ok_or(VerifyError::InvalidToken)
    }
}

struct KeySet {
    keys: HashMap<String, DecodingKey>,
    expires_at: Instant,
    reusable: bool,
}

impl KeySet {
    fn parse(body: &str, fetched_at: Instant, lifetime: Duration) -> Result<Self, VerifyError> {
        let document: GoogleKeys =
            serde_json::from_str(body).map_err(|_| VerifyError::KeysUnavailable)?;
        let mut keys = HashMap::new();
        for entry in document.keys {
            if entry.kty != "RSA" || entry.alg != "RS256" || entry.purpose != "sig" {
                continue;
            }
            let (Some(modulus), Some(exponent)) = (entry.n, entry.e) else {
                return Err(VerifyError::KeysUnavailable);
            };
            let key = DecodingKey::from_rsa_components(&modulus, &exponent)
                .map_err(|_| VerifyError::KeysUnavailable)?;
            if keys.insert(entry.kid, key).is_some() {
                return Err(VerifyError::KeysUnavailable);
            }
        }
        if keys.is_empty() {
            return Err(VerifyError::KeysUnavailable);
        }
        Ok(Self {
            keys,
            expires_at: fetched_at + lifetime,
            reusable: !lifetime.is_zero(),
        })
    }
}

#[derive(Deserialize)]
struct GoogleKeys {
    keys: Vec<GoogleKey>,
}

#[derive(Deserialize)]
struct GoogleKey {
    kid: String,
    kty: String,
    alg: String,
    #[serde(rename = "use")]
    purpose: String,
    n: Option<String>,
    e: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn fixtures() -> Value {
        serde_json::from_str(include_str!(
            "../tests/fixtures/synthetic-google-identity.json"
        ))
        .expect("synthetic Google identity fixtures")
    }

    fn token<'a>(fixtures: &'a Value, name: &str) -> &'a str {
        fixtures["tokens"][name]
            .as_str()
            .expect("signed test token")
    }

    fn keys(fixtures: &Value, name: &str, now: Instant) -> Result<KeySet, VerifyError> {
        KeySet::parse(&fixtures[name].to_string(), now, MAX_KEY_LIFETIME)
    }

    #[test]
    fn verifies_signature_and_google_mailbox_claims() {
        let fixtures = fixtures();
        let verifier = GoogleIdentity::new("desktop-client".to_owned());
        let now = Instant::now();

        for (name, address) in [
            ("valid", "fixture@gmail.com"),
            ("workspace", "fixture@example.test"),
        ] {
            let result = verifier
                .verify_with(token(&fixtures, name), now, || {
                    keys(&fixtures, "first", now)
                })
                .expect("valid Google mailbox");
            assert!(Some(result.mailbox) == Mailbox::parse(address));
        }

        for name in [
            "wrong_issuer",
            "wrong_audience",
            "wrong_presenter",
            "expired",
            "unverified",
            "external",
            "empty_subject",
        ] {
            assert!(
                matches!(
                    verifier.verify_with(token(&fixtures, name), now, || panic!(
                        "cached key was expected"
                    )),
                    Err(VerifyError::InvalidToken)
                ),
                "{name}"
            );
        }

        let valid = token(&fixtures, "valid");
        let (signed, signature) = valid
            .rsplit_once('.')
            .expect("synthetic token has a signature");
        let replacement = if signature.starts_with('A') { 'B' } else { 'A' };
        let tampered = format!("{signed}.{replacement}{}", &signature[1..]);
        assert!(matches!(
            verifier.verify_with(&tampered, now, || panic!("cached key was expected")),
            Err(VerifyError::InvalidToken)
        ));
    }

    #[test]
    fn refreshes_on_rotation_and_drops_retired_and_expired_keys() {
        let fixtures = fixtures();
        let verifier = GoogleIdentity::new("desktop-client".to_owned());
        let now = Instant::now();
        let valid = token(&fixtures, "valid");
        let rotated = token(&fixtures, "rotated");
        assert!(
            verifier
                .verify_with(valid, now, || keys(&fixtures, "first", now))
                .is_ok()
        );
        assert!(matches!(
            verifier.verify_with(rotated, now, || panic!("refresh should be throttled")),
            Err(VerifyError::InvalidToken)
        ));
        let later = now + MIN_REFRESH_INTERVAL;
        assert!(
            verifier
                .verify_with(rotated, later, || keys(&fixtures, "second", later))
                .is_ok()
        );
        assert!(matches!(
            verifier.verify_with(valid, later, || panic!("retired key must be gone")),
            Err(VerifyError::InvalidToken)
        ));
        assert!(matches!(
            verifier.verify_with(rotated, later + MAX_KEY_LIFETIME, || Err(
                VerifyError::KeysUnavailable
            )),
            Err(VerifyError::KeysUnavailable)
        ));
    }

    #[test]
    fn refetches_short_lived_keys_once_they_expire() {
        let fixtures = fixtures();
        let verifier = GoogleIdentity::new("desktop-client".to_owned());
        let now = Instant::now();
        let valid = token(&fixtures, "valid");
        let short_lived = |from: Instant| {
            KeySet::parse(&fixtures["first"].to_string(), from, Duration::from_secs(1))
        };
        assert!(
            verifier
                .verify_with(valid, now, || short_lived(now))
                .is_ok()
        );
        let later = now + Duration::from_secs(2);
        assert!(
            verifier
                .verify_with(valid, later, || short_lived(later))
                .is_ok()
        );
    }

    #[test]
    fn throttles_refreshes_of_keys_without_a_lifetime() {
        let fixtures = fixtures();
        let verifier = GoogleIdentity::new("desktop-client".to_owned());
        let now = Instant::now();
        let valid = token(&fixtures, "valid");
        assert!(
            verifier
                .verify_with(valid, now, || KeySet::parse(
                    &fixtures["first"].to_string(),
                    now + Duration::from_millis(300),
                    Duration::ZERO
                ))
                .is_ok()
        );
        assert!(matches!(
            verifier.verify_with(valid, now + Duration::from_secs(2), || panic!(
                "refresh should be throttled"
            )),
            Err(VerifyError::KeysUnavailable)
        ));
    }

    #[test]
    fn subtracts_age_and_caps_google_cache_lifetime() {
        let mut headers = ureq::http::HeaderMap::new();
        assert_eq!(key_lifetime(&headers), Duration::ZERO);
        headers.insert(
            "cache-control",
            ureq::http::HeaderValue::from_static("public, max-age=7200"),
        );
        headers.insert("age", ureq::http::HeaderValue::from_static("19"));
        assert_eq!(key_lifetime(&headers), MAX_KEY_LIFETIME);
        headers.insert("age", ureq::http::HeaderValue::from_static("7199"));
        assert_eq!(key_lifetime(&headers), Duration::from_secs(1));
    }
}
