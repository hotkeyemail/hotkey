//! The Google identity provider: OAuth 2.0 for desktop apps.
//!
//! The system browser authorizes with PKCE (S256), `state` and a nonce; a loopback
//! listener receives the redirect; the code is exchanged at Google's token endpoint;
//! the account identity is the `iss`/`sub` of the returned ID token. The stored
//! credential is the refresh token, which only ever lives in the OS credential store.
//!
//! Sign-in requests identity plus full Gmail access (`https://mail.google.com/`)
//! in one consent, so a connected account can synchronize without asking again.
//! Google lets the user untick Gmail access; such a sign-in is declined and its
//! token revoked rather than stored as a half-usable account.
mod access_token;
mod development_file;
mod identity;
mod loopback;
mod pkce;
mod push;
#[cfg(test)]
mod tests;
mod token_client;

use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use hotkey_gmail::WatchTopic;
use url::Url;
use zeroize::Zeroizing;

use self::{
    identity::verify_id_token,
    loopback::RedirectListener,
    token_client::{ClientCredentials, TokenClient},
};
use super::{
    ProviderError,
    credentials::Secret,
    provider::{
        AuthorizationRequest, AuthorizedAccount, IdentityProvider, ProviderFuture, PushChannel,
    },
};

const AUTHORIZATION_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const REVOCATION_ENDPOINT: &str = "https://oauth2.googleapis.com/revoke";
/// Full Gmail access, including permanent deletion. A restricted scope: official
/// distribution needs Google's verification (see docs/decisions.md).
const GMAIL_SCOPE: &str = "https://mail.google.com/";
const SCOPES: &str = "openid email https://mail.google.com/";

const CLIENT_ID_VARIABLE: &str = "HOTKEY_GOOGLE_CLIENT_ID";
const CLIENT_SECRET_VARIABLE: &str = "HOTKEY_GOOGLE_CLIENT_SECRET";
const RELAY_TOPIC_VARIABLE: &str = "HOTKEY_RELAY_TOPIC";
const RELAY_URL_VARIABLE: &str = "HOTKEY_RELAY_URL";

/// A non-empty process environment variable, else the same name in the development
/// `.env` file. An empty variable counts as unset so it cannot mask the file.
fn setting(name: &str) -> Option<String> {
    let from_environment = std::env::var(name).ok().filter(|value| !value.is_empty());
    let value = from_environment.or_else(|| development_file::lookup(name))?;
    (!value.is_empty()).then_some(value)
}

/// Opens a URL in the user's browser. A seam because tests stand in for the browser.
pub type OpenBrowser = Arc<dyn Fn(&str) -> Result<(), BrowserLaunchFailed> + Send + Sync>;

#[derive(Debug)]
pub struct BrowserLaunchFailed;

pub struct GoogleProvider {
    http: TokenClient,
    authorization_endpoint: String,
    open_browser: OpenBrowser,
    mail_enabled: bool,
    push_topic: Option<WatchTopic>,
}

impl GoogleProvider {
    /// A provider for the real Google endpoints, opening the system browser.
    pub fn new(client_id: String, client_secret: String) -> Self {
        let client = ClientCredentials {
            id: client_id,
            secret: Zeroizing::new(client_secret),
        };
        Self {
            http: TokenClient::new(
                client,
                TOKEN_ENDPOINT.to_owned(),
                REVOCATION_ENDPOINT.to_owned(),
                true,
            ),
            mail_enabled: true,
            push_topic: None,
            authorization_endpoint: AUTHORIZATION_ENDPOINT.to_owned(),
            open_browser: Arc::new(|url| open::that_detached(url).map_err(|_| BrowserLaunchFailed)),
        }
    }

    pub fn with_push_topic(mut self, topic: WatchTopic) -> Self {
        self.push_topic = Some(topic);
        self
    }

    /// Reads the OAuth client from `HOTKEY_GOOGLE_CLIENT_ID` and
    /// `HOTKEY_GOOGLE_CLIENT_SECRET`, falling back to the repository's `.env` file in
    /// debug builds. Returns `None` unless both are set, so a build without them
    /// reports sign-in as unavailable instead of failing mid-flow.
    pub fn from_environment() -> Option<Self> {
        let client_id = setting(CLIENT_ID_VARIABLE)?;
        let client_secret = setting(CLIENT_SECRET_VARIABLE)?;
        let provider = Self::new(client_id, client_secret);
        Some(
            match setting(RELAY_TOPIC_VARIABLE).and_then(|topic| WatchTopic::parse(&topic)) {
                Some(topic) => provider.with_push_topic(topic),
                None => provider,
            },
        )
    }

    /// Test constructor: plain-HTTP endpoints on a local fake server and a fake browser.
    #[cfg(test)]
    fn for_tests(
        client_id: &str,
        authorization_endpoint: String,
        token_endpoint: String,
        revoke_endpoint: String,
        open_browser: OpenBrowser,
    ) -> Self {
        let client = ClientCredentials {
            id: client_id.to_owned(),
            secret: Zeroizing::new("client-secret".to_owned()),
        };
        Self {
            http: TokenClient::new(client, token_endpoint, revoke_endpoint, false),
            mail_enabled: false,
            push_topic: None,
            authorization_endpoint,
            open_browser,
        }
    }

    async fn run_authorization(
        &self,
        request: AuthorizationRequest,
    ) -> Result<AuthorizedAccount, ProviderError> {
        let randomness = |_| ProviderError::Failed;
        let pkce = pkce::pkce().map_err(randomness)?;
        let state = pkce::random_token().map_err(randomness)?;
        let nonce = pkce::random_token().map_err(randomness)?;

        // Binding first means the redirect URI is known, and dropping this future
        // (cancel, timeout, disconnect) closes the port.
        let listener = RedirectListener::bind()
            .await
            .map_err(|_| ProviderError::Failed)?;
        let redirect_uri = listener.redirect_uri();
        let url = self.authorization_url(
            &redirect_uri,
            &pkce.challenge,
            &state,
            &nonce,
            request.login_hint.as_deref(),
        )?;
        (self.open_browser)(url.as_str()).map_err(|_| ProviderError::Failed)?;

        let code = listener.receive(&state).await?;
        let tokens = self
            .http
            .exchange_code(code, pkce.verifier, redirect_uri)
            .await?;

        let id_token = tokens.id_token.ok_or(ProviderError::Failed)?;
        // `prompt=consent` makes Google return a refresh token; without one the
        // account could not stay connected.
        let refresh_token = tokens.refresh_token.ok_or(ProviderError::Failed)?;
        if !grants_gmail_access(tokens.scope.as_deref()) {
            // Best effort: the token was never stored, and the attempt is reported
            // as declined either way.
            let _ = self.http.revoke(refresh_token).await;
            return Err(ProviderError::Denied);
        }
        let account = verify_id_token(&id_token, self.http.client_id(), &nonce, unix_time()?)
            .map_err(|_| ProviderError::Failed)?;
        Ok(AuthorizedAccount {
            identity: account.identity,
            email: account.email,
            credentials: Secret::new(refresh_token.into_bytes()),
        })
    }

    fn authorization_url(
        &self,
        redirect_uri: &str,
        challenge: &str,
        state: &str,
        nonce: &str,
        login_hint: Option<&str>,
    ) -> Result<Url, ProviderError> {
        let mut url =
            Url::parse(&self.authorization_endpoint).map_err(|_| ProviderError::Failed)?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("client_id", self.http.client_id())
                .append_pair("redirect_uri", redirect_uri)
                .append_pair("response_type", "code")
                .append_pair("scope", SCOPES)
                .append_pair("code_challenge", challenge)
                .append_pair("code_challenge_method", "S256")
                .append_pair("state", state)
                .append_pair("nonce", nonce)
                // Offline access plus forced consent is what returns a refresh token.
                .append_pair("access_type", "offline")
                .append_pair("prompt", "consent");
            if let Some(hint) = login_hint {
                query.append_pair("login_hint", hint);
            }
        }
        Ok(url)
    }
}

impl IdentityProvider for GoogleProvider {
    fn mail_provider(
        &self,
        account: hotkey_engine::AccountId,
        credentials: super::credentials::Credentials,
    ) -> Option<Arc<dyn hotkey_engine::provider::MailProvider>> {
        if !self.mail_enabled {
            return None;
        }
        let token = access_token::GoogleAccessToken::new(account, credentials, self.http.clone());
        Some(Arc::new(hotkey_gmail::Gmail::new(Arc::new(token))))
    }

    fn push_channel(
        &self,
        account: hotkey_engine::AccountId,
        credentials: super::credentials::Credentials,
    ) -> Option<Arc<dyn PushChannel>> {
        let topic = self.push_topic.clone().filter(|_| self.mail_enabled)?;
        let tokens = Arc::new(access_token::GoogleAccessToken::new(
            account,
            credentials,
            self.http.clone(),
        ));
        Some(Arc::new(push::GooglePushChannel::new(tokens, topic)))
    }

    fn authorize(
        &self,
        request: AuthorizationRequest,
    ) -> ProviderFuture<'_, Result<AuthorizedAccount, ProviderError>> {
        Box::pin(self.run_authorization(request))
    }

    fn revoke<'a>(
        &'a self,
        credentials: &'a Secret,
    ) -> ProviderFuture<'a, Result<(), ProviderError>> {
        Box::pin(async move {
            let token = String::from_utf8(credentials.expose().to_vec())
                .map_err(|_| ProviderError::Failed)?;
            self.http.revoke(token).await
        })
    }
}

pub fn relay_url_from_environment() -> Option<String> {
    setting(RELAY_URL_VARIABLE)
}

/// Whether the space-separated `scope` Google reports granting includes Gmail.
fn grants_gmail_access(granted: Option<&str>) -> bool {
    granted.is_some_and(|scopes| scopes.split(' ').any(|scope| scope == GMAIL_SCOPE))
}

/// Seconds since the Unix epoch. A clock before the epoch is a failure, not zero,
/// because token expiry checks would then pass wrongly.
fn unix_time() -> Result<u64, ProviderError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .map_err(|_| ProviderError::Failed)
}
