//! The Microsoft identity provider: OAuth 2.0 for a public desktop client.
//!
//! One multi-tenant registration (`common` authority) serves personal accounts and
//! Microsoft 365 work or school accounts. The system browser authorizes with PKCE
//! (S256), `state` and a nonce; a loopback listener receives the redirect; the code is
//! exchanged without a client secret; the account identity is the tenant-scoped issuer
//! and subject of the returned ID token. The stored credential is the refresh token,
//! which only ever lives in the OS credential store.
//!
//! Sign-in requests identity plus the Graph mail scopes in one consent. Microsoft
//! offers no revocation endpoint to public clients, so disconnecting only forgets the
//! token locally. The mail adapter does not exist yet, so a connected account has no
//! mail provider.
mod identity;
#[cfg(test)]
mod tests;

use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use url::Url;

use self::identity::verify_id_token;
use super::{
    ProviderError,
    credentials::Secret,
    oauth::{
        BrowserLaunchFailed, OpenBrowser,
        loopback::{RedirectHost, RedirectListener},
        pkce, setting,
        token_client::{ClientCredentials, TokenClient},
    },
    provider::{AuthorizationRequest, AuthorizedAccount, IdentityProvider, ProviderFuture},
};

const AUTHORIZATION_ENDPOINT: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN_ENDPOINT: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const SCOPES: &str = "openid email profile offline_access User.Read Mail.ReadWrite Mail.Send";
const REQUIRED_MAIL_SCOPES: [&str; 2] = ["Mail.ReadWrite", "Mail.Send"];
const GRAPH_SCOPE_PREFIX: &str = "https://graph.microsoft.com/";

const CLIENT_ID_VARIABLE: &str = "HOTKEY_MICROSOFT_CLIENT_ID";

pub struct MicrosoftProvider {
    http: TokenClient,
    authorization_endpoint: String,
    open_browser: OpenBrowser,
}

impl MicrosoftProvider {
    /// A provider for the real Microsoft endpoints, opening the system browser.
    pub fn new(client_id: String) -> Self {
        Self {
            http: TokenClient::new(
                ClientCredentials {
                    id: client_id,
                    secret: None,
                },
                TOKEN_ENDPOINT.to_owned(),
                None,
                true,
            ),
            authorization_endpoint: AUTHORIZATION_ENDPOINT.to_owned(),
            open_browser: Arc::new(|url| open::that_detached(url).map_err(|_| BrowserLaunchFailed)),
        }
    }

    /// Reads the application (client) ID from `HOTKEY_MICROSOFT_CLIENT_ID`, falling
    /// back to the repository's `.env` file in debug builds. Returns `None` when it is
    /// unset, so a build without it reports sign-in as unavailable instead of failing
    /// mid-flow.
    pub fn from_environment() -> Option<Self> {
        setting(CLIENT_ID_VARIABLE).map(Self::new)
    }

    /// Test constructor: plain-HTTP endpoints on a local fake server and a fake browser.
    #[cfg(test)]
    fn for_tests(
        client_id: &str,
        authorization_endpoint: String,
        token_endpoint: String,
        open_browser: OpenBrowser,
    ) -> Self {
        Self {
            http: TokenClient::new(
                ClientCredentials {
                    id: client_id.to_owned(),
                    secret: None,
                },
                token_endpoint,
                None,
                false,
            ),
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

        let listener = RedirectListener::bind(RedirectHost::Localhost)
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
        // `offline_access` is what returns a refresh token; without one the account
        // could not stay connected.
        let refresh_token = tokens.refresh_token.ok_or(ProviderError::Failed)?;
        if !grants_mail_access(tokens.scope.as_deref()) {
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
                .append_pair("response_mode", "query")
                .append_pair("scope", SCOPES)
                .append_pair("code_challenge", challenge)
                .append_pair("code_challenge_method", "S256")
                .append_pair("state", state)
                .append_pair("nonce", nonce)
                .append_pair("prompt", "select_account");
            if let Some(hint) = login_hint {
                query.append_pair("login_hint", hint);
            }
        }
        Ok(url)
    }
}

impl IdentityProvider for MicrosoftProvider {
    fn authorize(
        &self,
        request: AuthorizationRequest,
    ) -> ProviderFuture<'_, Result<AuthorizedAccount, ProviderError>> {
        Box::pin(self.run_authorization(request))
    }

    fn revoke<'a>(
        &'a self,
        _credentials: &'a Secret,
    ) -> ProviderFuture<'a, Result<(), ProviderError>> {
        Box::pin(async { Ok(()) })
    }
}

/// Whether the space-separated `scope` Microsoft reports granting includes every mail
/// scope. Scopes may carry the Graph resource prefix and differ in case.
fn grants_mail_access(granted: Option<&str>) -> bool {
    let Some(granted) = granted else {
        return false;
    };
    REQUIRED_MAIL_SCOPES.iter().all(|required| {
        granted.split(' ').any(|scope| {
            scope
                .strip_prefix(GRAPH_SCOPE_PREFIX)
                .unwrap_or(scope)
                .eq_ignore_ascii_case(required)
        })
    })
}

/// Seconds since the Unix epoch. A clock before the epoch is a failure, not zero,
/// because token expiry checks would then pass wrongly.
fn unix_time() -> Result<u64, ProviderError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .map_err(|_| ProviderError::Failed)
}
