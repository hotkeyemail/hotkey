use super::AccountStore;
use super::StoreError;
use crate::ThreadId;
use crate::mime::Unsubscribe;

const ONE_CLICK: &str = "one_click";
const MAILTO: &str = "mailto";
const LINK: &str = "link";

pub(super) struct StoredUnsubscribe {
    pub(super) kind: &'static str,
    pub(super) target: String,
    pub(super) subject: Option<String>,
}

impl StoredUnsubscribe {
    pub(super) fn of(unsubscribe: Option<&Unsubscribe>) -> Self {
        match unsubscribe {
            None => Self {
                kind: "",
                target: String::new(),
                subject: None,
            },
            Some(Unsubscribe::OneClick { url }) => Self {
                kind: ONE_CLICK,
                target: url.clone(),
                subject: None,
            },
            Some(Unsubscribe::Mailto { address, subject }) => Self {
                kind: MAILTO,
                target: address.clone(),
                subject: subject.clone(),
            },
            Some(Unsubscribe::Link { url }) => Self {
                kind: LINK,
                target: url.clone(),
                subject: None,
            },
        }
    }
}

fn from_columns(kind: &str, target: String, subject: Option<String>) -> Option<Unsubscribe> {
    match kind {
        ONE_CLICK => Some(Unsubscribe::OneClick { url: target }),
        MAILTO => Some(Unsubscribe::Mailto {
            address: target,
            subject,
        }),
        LINK => Some(Unsubscribe::Link { url: target }),
        _ => None,
    }
}

impl AccountStore {
    pub(crate) async fn thread_unsubscribe(
        &self,
        thread: ThreadId,
    ) -> Result<Option<Unsubscribe>, StoreError> {
        let thread_id = i64::from(thread.0);
        let row = sqlx::query!(
            "SELECT unsubscribe_kind, unsubscribe_target, unsubscribe_subject FROM messages
             WHERE thread_id = ? ORDER BY received_at DESC, message_id DESC LIMIT 1",
            thread_id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.and_then(|row| {
            from_columns(
                &row.unsubscribe_kind,
                row.unsubscribe_target,
                row.unsubscribe_subject,
            )
        }))
    }
}
