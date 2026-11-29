use crate::mime::Unsubscribe;
use crate::{AccountId, Engine, Error, ThreadId};

impl Engine {
    /// How the newest message of a conversation offers to end a subscription. A message
    /// whose body has not downloaded, or that was stored before the headers were read,
    /// offers none.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn thread_unsubscribe(
        &self,
        account: AccountId,
        thread: ThreadId,
    ) -> Result<Option<Unsubscribe>, Error> {
        Ok(self.readable(account)?.thread_unsubscribe(thread).await?)
    }
}
