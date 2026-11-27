//! Short-lived access tokens are kept in memory; refresh tokens stay in the credential store.
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use hotkey_engine::{
    AccountId,
    provider::{ProviderError, ProviderFuture},
};
use hotkey_gmail::AccessToken;
use zeroize::Zeroizing;

use super::{super::credentials::Credentials, token_client::TokenClient};

struct CachedToken {
    value: Zeroizing<String>,
    identity: Option<Zeroizing<String>>,
    expires_at: Instant,
}

pub struct GoogleAccessToken {
    account: AccountId,
    credentials: Credentials,
    client: TokenClient,
    cached: Mutex<Option<CachedToken>>,
}

impl GoogleAccessToken {
    pub async fn id_token(&self) -> Result<Zeroizing<String>, ProviderError> {
        let _ = self.access_token().await?;
        self.cached
            .lock()
            .map_err(|_| ProviderError::Temporary)?
            .as_ref()
            .and_then(|cached| cached.identity.clone())
            .ok_or(ProviderError::Temporary)
    }

    pub fn new(account: AccountId, credentials: Credentials, client: TokenClient) -> Self {
        Self {
            account,
            credentials,
            client,
            cached: Mutex::new(None),
        }
    }
}

impl AccessToken for GoogleAccessToken {
    fn access_token(&self) -> ProviderFuture<'_, String> {
        Box::pin(async move {
            if let Ok(cache) = self.cached.lock()
                && let Some(token) = cache
                    .as_ref()
                    .filter(|token| token.expires_at > Instant::now())
            {
                return Ok(token.value.to_string());
            }
            let secret = self
                .credentials
                .read(self.account)
                .await
                .map_err(|_| ProviderError::Temporary)?
                .ok_or(ProviderError::AuthorizationRejected)?;
            let token = std::str::from_utf8(secret.expose()).map_err(|_| ProviderError::Failed)?;
            let refreshed = self
                .client
                .refresh(Zeroizing::new(token.to_owned()))
                .await?;
            if refreshed.access_token.is_empty() {
                return Err(ProviderError::Failed);
            }
            let value = Zeroizing::new(refreshed.access_token);
            let lifetime = Duration::from_secs(refreshed.expires_in.saturating_sub(60));
            let expires_at = Instant::now()
                .checked_add(lifetime)
                .ok_or(ProviderError::Failed)?;
            if let Ok(mut cache) = self.cached.lock() {
                *cache = Some(CachedToken {
                    value: Zeroizing::new(value.to_string()),
                    identity: refreshed.id_token.map(Zeroizing::new),
                    expires_at,
                });
            }
            Ok(value.to_string())
        })
    }

    fn invalidate(&self) {
        if let Ok(mut cache) = self.cached.lock() {
            *cache = None;
        }
    }
}
