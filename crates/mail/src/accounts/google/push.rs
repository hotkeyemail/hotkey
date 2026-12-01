use std::{sync::Arc, time::SystemTime};

use hotkey_engine::provider::ProviderError;
use hotkey_gmail::{Gmail, WatchTopic};

use super::access_token::GoogleAccessToken;
use super::{super::provider::ProviderFuture, super::provider::PushChannel};

pub struct GooglePushChannel {
    tokens: Arc<GoogleAccessToken>,
    gmail: Gmail,
    topic: WatchTopic,
}

impl GooglePushChannel {
    pub fn new(tokens: Arc<GoogleAccessToken>, topic: WatchTopic) -> Self {
        Self {
            gmail: Gmail::new(tokens.clone()),
            tokens,
            topic,
        }
    }
}

impl PushChannel for GooglePushChannel {
    fn id_token(&self) -> ProviderFuture<'_, Result<String, ProviderError>> {
        Box::pin(self.tokens.id_token())
    }

    fn start(&self) -> ProviderFuture<'_, Result<SystemTime, ProviderError>> {
        Box::pin(async move { Ok(self.gmail.start_watch(&self.topic).await?.expires_at) })
    }

    fn stop(&self) -> ProviderFuture<'_, Result<(), ProviderError>> {
        Box::pin(self.gmail.stop_watch())
    }
}
