//! The OAuth 2.0 desktop-app pieces every identity provider shares: PKCE values, the
//! loopback redirect listener, the token endpoint client and development settings.
//! Provider modules own endpoints, scopes and identity rules.
pub(super) mod development_file;
pub(super) mod id_token;
pub(super) mod loopback;
pub(super) mod pkce;
#[cfg(test)]
pub(super) mod test_support;
pub(super) mod token_client;

use std::sync::Arc;

/// A non-empty process environment variable, else the same name in the development
/// `.env` file. An empty variable counts as unset so it cannot mask the file.
pub(super) fn setting(name: &str) -> Option<String> {
    let from_environment = std::env::var(name).ok().filter(|value| !value.is_empty());
    let value = from_environment.or_else(|| development_file::lookup(name))?;
    (!value.is_empty()).then_some(value)
}

/// Opens a URL in the user's browser. A seam because tests stand in for the browser.
pub type OpenBrowser = Arc<dyn Fn(&str) -> Result<(), BrowserLaunchFailed> + Send + Sync>;

#[derive(Debug)]
pub struct BrowserLaunchFailed;
