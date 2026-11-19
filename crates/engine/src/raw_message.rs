//! Reading a message's raw copy back, for export and for reparsing after a parser fix.
use crate::store::RawRead;
use crate::{AccountId, Engine, Error, MessageId};

impl Engine {
    /// The message as the provider delivered it (RFC 5322), expanded from its
    /// compressed copy. Message content: never log it.
    ///
    /// # Errors
    /// `MessageNotFound`; `RawCopyUnavailable` when no complete copy is stored (a
    /// message too large to keep, one with headers only, or one stored before raw
    /// copies were kept), or the stored copy is damaged; `UnknownAccount`;
    /// `SourceUnavailable`.
    pub async fn raw_message(
        &self,
        account: AccountId,
        message: MessageId,
    ) -> Result<Vec<u8>, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        match store.raw_message(message).await? {
            RawRead::Bytes(raw) => Ok(raw),
            RawRead::NoMessage => Err(Error::MessageNotFound),
            RawRead::Partial | RawRead::Damaged => Err(Error::RawCopyUnavailable),
        }
    }
}
