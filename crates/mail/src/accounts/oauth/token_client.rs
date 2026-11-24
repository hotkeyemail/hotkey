//! HTTPS calls to a provider's token and revocation endpoints.
//!
//! `ureq` is blocking, so every call runs on a blocking thread, like credential-store
//! access. A call already in flight cannot be cancelled when its caller is dropped;
//! the global timeout bounds how long it lingers, and its result is discarded.
use std::{sync::Arc, time::Duration};

use serde::Deserialize;
use zeroize::Zeroizing;

use super::super::ProviderError;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Token responses are small; refuse anything that is not.
const MAX_RESPONSE_BYTES: u64 = 64 * 1024;

/// The OAuth client registered for this app. Google issues a secret even to desktop
/// clients but does not treat it as confidential; public clients such as Microsoft's
/// have none. A secret still never gets logged or committed.
pub struct ClientCredentials {
    pub id: String,
    pub secret: Option<Zeroizing<String>>,
}

impl ClientCredentials {
    fn with_client<'a>(&'a self, mut fields: Vec<(&'a str, &'a str)>) -> Vec<(&'a str, &'a str)> {
        fields.push(("client_id", self.id.as_str()));
        if let Some(secret) = &self.secret {
            fields.push(("client_secret", secret.as_str()));
        }
        fields
    }
}

/// What the code exchange returns. Deliberately without `Debug`: it holds tokens.
#[derive(Deserialize)]
pub struct TokenResponse {
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    /// The scopes actually granted, space-separated. The user may untick some.
    pub scope: Option<String>,
}

#[derive(Deserialize)]
pub struct RefreshedToken {
    pub access_token: String,
    pub expires_in: u64,
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: Option<String>,
}

#[derive(Clone)]
pub struct TokenClient {
    agent: ureq::Agent,
    token_endpoint: String,
    revoke_endpoint: Option<String>,
    client: Arc<ClientCredentials>,
}

impl TokenClient {
    /// `https_only` is true for real provider endpoints. Only tests talking to a local
    /// fake server turn it off. A provider without a revocation endpoint passes `None`,
    /// and revoking then succeeds without a request.
    pub fn new(
        client: ClientCredentials,
        token_endpoint: String,
        revoke_endpoint: Option<String>,
        https_only: bool,
    ) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .https_only(https_only)
            // ureq defaults to Rustls even when only native-tls is compiled in, and
            // then panics on the first https request.
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .max_redirects(0)
            // Statuses are interpreted here, not turned into opaque errors.
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            agent,
            token_endpoint,
            revoke_endpoint,
            client: Arc::new(client),
        }
    }

    pub fn client_id(&self) -> &str {
        &self.client.id
    }

    /// Trades the authorization code for tokens, proving possession of the PKCE
    /// verifier.
    ///
    /// # Errors
    /// Returns `Failed` for any network, status or format problem.
    pub async fn exchange_code(
        &self,
        code: String,
        verifier: String,
        redirect_uri: String,
    ) -> Result<TokenResponse, ProviderError> {
        let client = self.clone();
        tokio::task::spawn_blocking(move || {
            client.exchange_code_blocking(&code, &verifier, &redirect_uri)
        })
        .await
        .unwrap_or(Err(ProviderError::Failed))
    }

    /// Refreshes a stored credential. Only an invalid grant means reconnect is needed.
    pub async fn refresh(
        &self,
        token: Zeroizing<String>,
    ) -> Result<RefreshedToken, hotkey_engine::provider::ProviderError> {
        let client = self.clone();
        tokio::task::spawn_blocking(move || {
            use hotkey_engine::provider::ProviderError as MailError;
            let mut response = client
                .agent
                .post(&client.token_endpoint)
                .send_form(client.client.with_client(vec![
                    ("grant_type", "refresh_token"),
                    ("refresh_token", token.as_str()),
                ]))
                .map_err(|_| MailError::Temporary)?;
            let status = response.status().as_u16();
            let body = read_limited(&mut response).map_err(|_| MailError::Temporary)?;
            if status == 400 {
                let error: ErrorResponse =
                    serde_json::from_str(&body).map_err(|_| MailError::Failed)?;
                if error.error.as_deref() == Some("invalid_grant") {
                    return Err(MailError::AuthorizationRejected);
                }
            }
            if status == 429 || status >= 500 {
                return Err(MailError::Temporary);
            }
            if !(200..300).contains(&status) {
                return Err(MailError::Failed);
            }
            serde_json::from_str(&body).map_err(|_| MailError::Failed)
        })
        .await
        .map_err(|_| hotkey_engine::provider::ProviderError::Temporary)?
    }

    /// Asks the provider to revoke a refresh token. A token Google already considers
    /// invalid counts as revoked.
    ///
    /// # Errors
    /// Returns `Failed` if Google could not be told.
    pub async fn revoke(&self, token: String) -> Result<(), ProviderError> {
        let client = self.clone();
        tokio::task::spawn_blocking(move || client.revoke_blocking(&token))
            .await
            .unwrap_or(Err(ProviderError::Failed))
    }

    fn exchange_code_blocking(
        &self,
        code: &str,
        verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenResponse, ProviderError> {
        let mut response = self
            .agent
            .post(&self.token_endpoint)
            .send_form(self.client.with_client(vec![
                ("grant_type", "authorization_code"),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect_uri),
            ]))
            .map_err(|_| ProviderError::Failed)?;
        if !response.status().is_success() {
            return Err(ProviderError::Failed);
        }
        let body = read_limited(&mut response)?;
        serde_json::from_str(&body).map_err(|_| ProviderError::Failed)
    }

    fn revoke_blocking(&self, token: &str) -> Result<(), ProviderError> {
        let Some(endpoint) = &self.revoke_endpoint else {
            return Ok(());
        };
        let mut response = self
            .agent
            .post(endpoint)
            .send_form([("token", token)])
            .map_err(|_| ProviderError::Failed)?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        if status.as_u16() == 400 {
            let body = read_limited(&mut response)?;
            let error: ErrorResponse =
                serde_json::from_str(&body).map_err(|_| ProviderError::Failed)?;
            if error.error.as_deref() == Some("invalid_token") {
                return Ok(());
            }
        }
        Err(ProviderError::Failed)
    }
}

fn read_limited(response: &mut ureq::http::Response<ureq::Body>) -> Result<String, ProviderError> {
    response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .map_err(|_| ProviderError::Failed)
}

#[cfg(test)]
mod tests {
    use std::{io::Read, net::TcpListener, thread};

    use super::*;

    /// Regression: with only native-tls compiled in, ureq still defaulted to Rustls
    /// and panicked on the first https request, which only a live Google run hit.
    /// The peer here is not a TLS server, so the request fails, but it must fail with
    /// an error from the native TLS stack instead of panicking.
    #[test]
    fn https_requests_use_the_native_tls_stack() -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let peer = thread::spawn(move || {
            if let Ok((mut connection, _)) = listener.accept() {
                let mut hello = [0_u8; 512];
                let _ = connection.read(&mut hello);
            }
        });
        let client = TokenClient::new(
            ClientCredentials {
                id: "client".to_owned(),
                secret: Some(Zeroizing::new("secret".to_owned())),
            },
            format!("https://127.0.0.1:{port}/token"),
            Some(format!("https://127.0.0.1:{port}/revoke")),
            true,
        );

        let outcome = client.exchange_code_blocking("code", "verifier", "http://127.0.0.1/cb");

        assert!(outcome.is_err());
        peer.join().map_err(|_| "peer thread panicked")?;
        Ok(())
    }
}
