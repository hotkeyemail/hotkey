//! Local word search over sender, subject and body.
//!
//! The index is SQLite FTS5 inside each account's database and is updated in the
//! same transactions as the messages, so it never lags behind stored mail. Mail
//! not downloaded yet cannot be found: results carry the account's sync coverage
//! so the interface can say the search is incomplete while history backfills.
use crate::conversations::{
    Source, conversation_of, least_complete, older_than, sort_newest_first,
};
use crate::{
    AccountId, Conversation, Engine, Error, MailboxId, MessageId, MessageSummary, PageCursor,
    StorageEvent, SyncCoverage,
};

/// The most results one search returns.
pub const MAX_SEARCH_RESULTS: u32 = 100;

/// Structured predicates combined with AND on a single matching message.
/// Addresses are literal, case-insensitive substrings; dates are Unix milliseconds.
#[derive(Default, Clone)]
pub struct SearchFilters {
    pub sender: Option<String>,
    pub recipient: Option<String>,
    pub received_after: Option<i64>,
    pub received_before: Option<i64>,
    pub mailbox: Option<MailboxId>,
    pub has_attachment: bool,
    /// Return the newest matching message of each thread, once across all pages.
    pub conversations: bool,
}

impl SearchFilters {
    fn is_empty(&self) -> bool {
        self.sender.is_none()
            && self.recipient.is_none()
            && self.received_after.is_none()
            && self.received_before.is_none()
            && self.mailbox.is_none()
            && !self.has_attachment
    }
}

/// Matches, newest first, and how much of the account's mail they were found in.
pub struct SearchResults {
    pub messages: Vec<MessageSummary>,
    pub coverage: SyncCoverage,
}

/// Which mail a conversation search reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    Account(AccountId),
    /// Every readable account, merged.
    AllAccounts,
}

/// One page of conversations found by a search, newest first.
pub struct ConversationSearchResults {
    /// Each conversation's `latest` is its newest matching message; its counts
    /// cover the whole conversation.
    pub conversations: Vec<Conversation>,
    /// How much of each searched account's mail is downloaded.
    pub account_coverage: Vec<(AccountId, SyncCoverage)>,
    /// The least complete of `account_coverage`; `Complete` when no account was searched.
    pub coverage: SyncCoverage,
    /// The position of the next older page, if there is one.
    pub older: Option<PageCursor>,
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

/// One match in a cross-account search.
pub struct SearchHit {
    pub account_id: AccountId,
    pub message: MessageSummary,
}

/// A unified page and per-account coverage (an account still backfilling is incomplete).
pub struct UnifiedSearchResults {
    pub hits: Vec<SearchHit>,
    pub coverage: Vec<(AccountId, SyncCoverage)>,
    pub older: Option<crate::PageCursor>,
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

/// Calendar dates in query syntax are UTC midnight, with an exclusive upper bound.
fn search_date(value: &str) -> Option<i64> {
    if value.len() != 10 {
        return None;
    }
    let date = mail_parser::DateTime::parse_rfc3339(&format!("{value}T00:00:00Z"))?;
    let max_day = match date.month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if date.year % 4 == 0 && (date.year % 100 != 0 || date.year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    };
    if date.day == 0 || date.day > max_day || date.to_rfc3339().get(..10)? != value {
        return None;
    }
    date.to_timestamp().checked_mul(1000)
}

struct ParsedQuery {
    words: String,
    filters: SearchFilters,
    mailbox_name: Option<String>,
}

fn parse_query(text: &str, mut filters: SearchFilters) -> ParsedQuery {
    let mut words = Vec::new();
    let mut mailbox_name = None;
    for word in text.split_whitespace() {
        let Some((key, value)) = word.split_once(':').filter(|(_, value)| !value.is_empty()) else {
            words.push(word);
            continue;
        };
        match key {
            "from" if filters.sender.is_none() => filters.sender = Some(value.into()),
            "to" if filters.recipient.is_none() => filters.recipient = Some(value.into()),
            "has" if value == "attachment" => filters.has_attachment = true,
            "after" if filters.received_after.is_none() => {
                if let Some(date) = search_date(value) {
                    filters.received_after = Some(date);
                } else {
                    words.push(word);
                }
            }
            "before" if filters.received_before.is_none() => {
                if let Some(date) = search_date(value) {
                    filters.received_before = Some(date);
                } else {
                    words.push(word);
                }
            }
            "in" if mailbox_name.is_none() && filters.mailbox.is_none() => {
                mailbox_name = Some(value.to_owned());
            }
            _ => words.push(word),
        }
    }
    ParsedQuery {
        words: words.join(" "),
        filters,
        mailbox_name,
    }
}

impl Engine {
    async fn mailbox_named(
        &self,
        account: AccountId,
        name: &str,
    ) -> Result<Option<MailboxId>, Error> {
        let mailboxes = self.readable(account)?.mailboxes().await?;
        Ok(mailboxes
            .iter()
            .find(|mailbox| mailbox.name.eq_ignore_ascii_case(name))
            .map(|mailbox| mailbox.id))
    }

    /// Searches downloaded mail and lists the matching conversations, newest first:
    /// up to `limit` (clamped to 1..=[`MAX_SEARCH_RESULTS`]) older than `after`.
    ///
    /// The text takes search words and `from:`, `to:`, `has:attachment`, `after:`,
    /// `before:` and `in:`. An `in:` name is looked up in each account, and an account
    /// without such a mailbox has no matches. Trash and mail the provider no longer
    /// has are left out. With `unread_only`, the matching message must be unread.
    /// Text with no searchable word and no filter finds nothing.
    ///
    /// A search of all accounts covers those that can be read.
    ///
    /// # Errors
    /// Returns `InvalidPage` for a position from another account on a one-account
    /// search, `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn search_conversations(
        &self,
        scope: SearchScope,
        text: &str,
        limit: u32,
        unread_only: bool,
        after: Option<PageCursor>,
    ) -> Result<ConversationSearchResults, Error> {
        let sources: Vec<(AccountId, _)> = match scope {
            SearchScope::Account(account) => {
                if after.is_some_and(|cursor| cursor.account_id != account) {
                    return Err(Error::InvalidPage);
                }
                vec![(account, self.readable(account)?)]
            }
            SearchScope::AllAccounts => self
                .readable_inboxes()
                .into_iter()
                .map(|Source { account, store, .. }| (account, store))
                .collect(),
        };
        let parsed = parse_query(text, SearchFilters::default());
        let expression = match_expression(&parsed.words);
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS);
        let page_size = usize::try_from(limit).map_err(|_| Error::InvalidPage)?;

        let mut conversations = Vec::new();
        let mut account_coverage = Vec::with_capacity(sources.len());
        for (account, store) in sources {
            account_coverage.push((account, store.sync_coverage().await?));
            let mut filters = parsed.filters.clone();
            filters.conversations = true;
            if let Some(name) = &parsed.mailbox_name {
                let Some(mailbox) = self.mailbox_named(account, name).await? else {
                    continue;
                };
                filters.mailbox = Some(mailbox);
            }
            if expression.is_none() && filters.is_empty() {
                continue;
            }
            // One extra per account proves whether an older page exists.
            let records = store
                .matching(
                    expression.as_deref(),
                    &filters,
                    i64::from(limit) + 1,
                    unread_only,
                    older_than(account, after),
                )
                .await?;
            conversations.extend(
                records
                    .into_iter()
                    .map(|record| conversation_of(account, record)),
            );
        }
        sort_newest_first(&mut conversations);
        let more = conversations.len() > page_size;
        conversations.truncate(page_size);
        let older = conversations
            .last()
            .filter(|_| more)
            .map(Conversation::cursor);
        let coverage = least_complete(account_coverage.iter().map(|(_, coverage)| *coverage));
        Ok(ConversationSearchResults {
            conversations,
            account_coverage,
            coverage,
            older,
        })
    }

    /// Searches the account's downloaded mail, once per matching conversation, excluding Trash and mail the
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
        let mut parsed = parse_query(
            text,
            SearchFilters {
                conversations: true,
                ..Default::default()
            },
        );
        if let Some(name) = &parsed.mailbox_name {
            let Some(mailbox) = self.mailbox_named(account, name).await? else {
                return Ok(SearchResults {
                    messages: Vec::new(),
                    coverage: self.readable(account)?.sync_coverage().await?,
                });
            };
            parsed.filters.mailbox = Some(mailbox);
        }
        self.search_with_filters(
            account,
            &parsed.words,
            &parsed.filters,
            limit,
            unread_only,
            after,
        )
        .await
    }

    /// Search downloaded mail with structured filters and optional conversation grouping.
    /// An empty text query is allowed when at least one filter is supplied.
    ///
    /// # Errors
    /// Returns account/read/storage errors.
    pub async fn search_with_filters(
        &self,
        account: AccountId,
        text: &str,
        filters: &SearchFilters,
        limit: u32,
        unread_only: bool,
        after: Option<SearchCursor>,
    ) -> Result<SearchResults, Error> {
        let store = self.readable(account)?;
        let coverage = store.sync_coverage().await?;
        let expression = match_expression(text);
        if expression.is_none() && filters.is_empty() {
            return Ok(SearchResults {
                messages: Vec::new(),
                coverage,
            });
        }
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS);
        let messages = store
            .search_with_filters(expression.as_deref(), filters, limit, unread_only, after)
            .await?;
        Ok(SearchResults { messages, coverage })
    }

    /// Searches every readable account, with stable arrival/account/message ordering.
    /// The text takes the same `from:`, `to:`, `has:attachment`, `after:`, `before:` and
    /// `in:` words as [`Engine::search_page`]; an `in:` name is looked up in each account
    /// and an account without such a mailbox has no matches. `filters` applies on top and
    /// cannot name a mailbox, which belongs to one account.
    ///
    /// # Errors
    /// Returns `InvalidPage` for a mailbox filter, or a storage/read error.
    pub async fn search_unified(
        &self,
        text: &str,
        filters: &SearchFilters,
        limit: u32,
        unread_only: bool,
        after: Option<crate::PageCursor>,
    ) -> Result<UnifiedSearchResults, Error> {
        if filters.mailbox.is_some() {
            return Err(Error::InvalidPage);
        }
        let parsed = parse_query(text, filters.clone());
        let accounts: Vec<AccountId> = self
            .accounts
            .read()
            .map_err(|_| Error::SourceUnavailable)?
            .values()
            .filter(|open| open.account.capabilities.read_inbox && open.store.is_some())
            .map(|open| open.account.id)
            .collect();
        // One extra per account proves whether a following page exists.
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS - 1);
        let mut hits = Vec::new();
        let mut coverage = Vec::new();
        for account in accounts {
            let cursor = after.map(|cursor| SearchCursor {
                received_at: cursor.received_at,
                message_id: if account == cursor.account_id {
                    cursor.message_id
                } else if account < cursor.account_id {
                    MessageId(u32::MAX)
                } else {
                    MessageId(0)
                },
            });
            let mut account_filters = parsed.filters.clone();
            if let Some(name) = &parsed.mailbox_name {
                let Some(mailbox) = self.mailbox_named(account, name).await? else {
                    coverage.push((account, self.readable(account)?.sync_coverage().await?));
                    continue;
                };
                account_filters.mailbox = Some(mailbox);
            }
            let results = self
                .search_with_filters(
                    account,
                    &parsed.words,
                    &account_filters,
                    limit + 1,
                    unread_only,
                    cursor,
                )
                .await?;
            coverage.push((account, results.coverage));
            hits.extend(results.messages.into_iter().map(|message| SearchHit {
                account_id: account,
                message,
            }));
        }
        hits.sort_by_key(|hit| {
            std::cmp::Reverse((hit.message.received_at, hit.account_id, hit.message.id))
        });
        let more = hits.len() > limit as usize;
        hits.truncate(limit as usize);
        let older = hits.last().filter(|_| more).map(|hit| crate::PageCursor {
            received_at: hit.message.received_at,
            account_id: hit.account_id,
            message_id: hit.message.id,
        });
        Ok(UnifiedSearchResults {
            hits,
            coverage,
            older,
        })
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
    use super::{match_expression, search_date};
    #[test]
    fn dates_are_real_calendar_days_at_utc_midnight() {
        assert_eq!(search_date("1970-01-01"), Some(0));
        assert!(search_date("2024-02-29").is_some());
        for date in [
            "2026-02-29",
            "2026-04-31",
            "2026-00-10",
            "2026-1-01",
            "invalid",
        ] {
            assert_eq!(search_date(date), None);
        }
    }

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
