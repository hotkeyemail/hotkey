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

#[derive(Clone)]
struct CachedTokens {
    access: Zeroizing<String>,
    identity: Option<Zeroizing<String>>,
    expires_at: Instant,
}

pub struct GoogleAccessToken {
    account: AccountId,
    credentials: Credentials,
    client: TokenClient,
    cached: Mutex<Option<CachedTokens>>,
}

impl GoogleAccessToken {
    pub fn new(account: AccountId, credentials: Credentials, client: TokenClient) -> Self {
        Self {
            account,
            credentials,
            client,
            cached: Mutex::new(None),
        }
    }

    pub async fn id_token(&self) -> Result<String, ProviderError> {
        self.current()
            .await?
            .identity
            .map(|token| token.to_string())
            .ok_or(ProviderError::Failed)
    }

    async fn current(&self) -> Result<CachedTokens, ProviderError> {
        if let Ok(cache) = self.cached.lock()
            && let Some(tokens) = cache
                .as_ref()
                .filter(|tokens| tokens.expires_at > Instant::now())
        {
            return Ok(tokens.clone());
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
        let lifetime = Duration::from_secs(refreshed.expires_in.saturating_sub(60));
        let tokens = CachedTokens {
            access: Zeroizing::new(refreshed.access_token),
            identity: refreshed
                .id_token
                .filter(|token| !token.is_empty())
                .map(Zeroizing::new),
            expires_at: Instant::now()
                .checked_add(lifetime)
                .ok_or(ProviderError::Failed)?,
        };
        if let Ok(mut cache) = self.cached.lock() {
            *cache = Some(tokens.clone());
        }
        Ok(tokens)
    }
}

impl AccessToken for GoogleAccessToken {
    fn access_token(&self) -> ProviderFuture<'_, String> {
        Box::pin(async move { Ok(self.current().await?.access.to_string()) })
    }

    fn invalidate(&self) {
        if let Ok(mut cache) = self.cached.lock() {
            *cache = None;
        }
    }
}
