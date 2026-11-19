//! Local word search over sender, subject and body.
//!
//! The index is SQLite FTS5 inside each account's database and is updated in the
//! same transactions as the messages, so it never lags behind stored mail. Mail
//! not downloaded yet cannot be found: results carry the account's sync coverage
//! so the interface can say the search is incomplete while history backfills.
use crate::{AccountId, Engine, Error, MessageId, MessageSummary, StorageEvent, SyncCoverage};

/// The most results one search returns.
pub const MAX_SEARCH_RESULTS: u32 = 100;

/// Matches, newest first, and how much of the account's mail they were found in.
pub struct SearchResults {
    pub messages: Vec<MessageSummary>,
    pub coverage: SyncCoverage,
}

/// Where a page of results ends: the last message it showed. The next page holds
/// the matches older than it, found by position rather than by counting, so pages
/// stay put while synchronization adds mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchCursor {
    /// Arrival time in milliseconds since the Unix epoch.
    pub received_at: i64,
    pub message_id: MessageId,
}

impl SearchCursor {
    /// The position of `message`, to continue after it.
    #[must_use]
    pub fn after(message: &MessageSummary) -> Self {
        Self {
            received_at: message.received_at,
            message_id: message.id,
        }
    }
}

/// Turns what the user typed into an FTS5 expression, or `None` when it holds no
/// searchable word.
///
/// Every whitespace-separated term becomes a quoted phrase, so punctuation,
/// operators and quotes in the input are text, never FTS syntax: a search such as
/// `ana@example.test` or `account_id` finds those words in order, and `"` or `-`
/// cannot make the query fail. All terms must match, and the last one matches as a
/// prefix so results narrow while the user is still typing.
pub(crate) fn match_expression(text: &str) -> Option<String> {
    let terms: Vec<&str> = text
        .split_whitespace()
        .filter(|term| term.chars().any(char::is_alphanumeric))
        .collect();
    let last = terms.len().checked_sub(1)?;
    let quoted: Vec<String> = terms
        .iter()
        .enumerate()
        .map(|(index, term)| {
            let phrase = format!("\"{}\"", term.replace('"', "\"\""));
            if index == last {
                format!("{phrase}*")
            } else {
                phrase
            }
        })
        .collect();
    Some(quoted.join(" "))
}

impl Engine {
    /// Searches the account's downloaded mail, excluding Trash and mail the
    /// provider no longer has. At most [`MAX_SEARCH_RESULTS`] come back, newest
    /// first. Text with no searchable word finds nothing.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn search(
        &self,
        account: AccountId,
        text: &str,
        limit: u32,
    ) -> Result<SearchResults, Error> {
        self.search_filtered(account, text, limit, false).await
    }

    /// Like [`Engine::search`], optionally leaving out messages already read.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn search_filtered(
        &self,
        account: AccountId,
        text: &str,
        limit: u32,
        unread_only: bool,
    ) -> Result<SearchResults, Error> {
        self.search_page(account, text, limit, unread_only, None)
            .await
    }

    /// Like [`Engine::search_filtered`], continuing after `after`: the page of
    /// matches older than the last one the previous page showed. `None` starts at
    /// the newest.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn search_page(
        &self,
        account: AccountId,
        text: &str,
        limit: u32,
        unread_only: bool,
        after: Option<SearchCursor>,
    ) -> Result<SearchResults, Error> {
        let store = self.readable(account)?;
        let coverage = store.sync_coverage().await?;
        let Some(expression) = match_expression(text) else {
            return Ok(SearchResults {
                messages: Vec::new(),
                coverage,
            });
        };
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS);
        let messages = store
            .search_page(&expression, limit, unread_only, after)
            .await?;
        Ok(SearchResults { messages, coverage })
    }

    /// Recreates the account's search index from its stored messages. The index is
    /// disposable; this repairs one that was lost or damaged. Progress is reported
    /// as [`StorageEvent::SearchIndexRebuilding`] events; searches keep working from
    /// the old index until the new one replaces it.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `SourceUnavailable`.
    pub async fn rebuild_search_index(&self, account: AccountId) -> Result<(), Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let events = self.storage_events.clone();
        let outcome = store
            .rebuild_search_index(&move |rebuilt, total| {
                let _ = events.send(StorageEvent::SearchIndexRebuilding {
                    account,
                    rebuilt,
                    total,
                });
            })
            .await;
        self.report_storage(match outcome {
            Ok(()) => StorageEvent::SearchIndexRebuilt { account },
            Err(_) => StorageEvent::SearchIndexRebuildFailed { account },
        });
        Ok(outcome?)
    }
}

#[cfg(test)]
mod tests {
    use super::match_expression;

    #[test]
    fn every_term_is_a_quoted_phrase_and_the_last_is_a_prefix() {
        assert_eq!(
            match_expression("quarterly report").as_deref(),
            Some(r#""quarterly" "report"*"#)
        );
        assert_eq!(
            match_expression("ana@example.test").as_deref(),
            Some(r#""ana@example.test"*"#)
        );
    }

    #[test]
    fn operators_and_quotes_in_the_input_are_plain_text() {
        assert_eq!(
            match_expression(r#"say "hi" OR NOT -x"#).as_deref(),
            Some(r#""say" """hi""" "OR" "NOT" "-x"*"#)
        );
    }

    #[test]
    fn input_without_a_word_is_no_search() {
        for text in ["", "   ", "-", "\"\"", "** ::"] {
            assert_eq!(match_expression(text), None, "{text:?}");
        }
    }
}
