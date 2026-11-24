//! Transport for searching an account's downloaded mail.
//!
//! The search runs in the engine over the account's local full-text index and never
//! touches the network. Query text is the person's own words: it is validated and
//! handed on, never logged, and never part of an error.
use std::sync::Arc;

use hotkey_engine::{
    AccountId, Engine, MAX_SEARCH_RESULTS, MessageId, PageCursor, SearchCursor, SearchFilters,
};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::{CommandError, MailCoverage, Message};

/// The longest query accepted, in characters. Longer text is a paste, not a search.
const MAX_QUERY_CHARACTERS: usize = 256;

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchRequest {
    account_id: u32,
    query: String,
    /// How many results to return, 1 to 99: the engine returns at most 100, and the
    /// one beyond the limit shows whether more matches exist.
    limit: u32,
    /// Leave out messages that are already read.
    unread_only: bool,
    /// The `next` cursor of the previous page, to continue with older matches.
    /// `null` starts at the newest.
    after: Option<String>,
}

/// The newest matches and how much of the account's mail they were found in.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    messages: Vec<Message>,
    /// How much of the account's history is downloaded. Mail that is not
    /// downloaded yet cannot be found.
    coverage: MailCoverage,
    /// Whether every message of the account has been downloaded, so nothing the
    /// query matches can be missing.
    complete: bool,
    /// Whether more matches exist than were returned.
    more_available: bool,
    /// Send this as `after` for the next, older page; `null` on the last page.
    next: Option<String>,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnifiedSearchRequest {
    query: String,
    limit: u32,
    unread_only: bool,
    after: Option<String>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedSearchHit {
    account_id: u32,
    message: Message,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountCoverage {
    account_id: u32,
    coverage: MailCoverage,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedSearchResponse {
    hits: Vec<UnifiedSearchHit>,
    coverage: Vec<AccountCoverage>,
    complete: bool,
    more_available: bool,
    next: Option<String>,
}

/// Encodes a position as `<arrival time>.<message id>`.
fn encode_cursor(cursor: SearchCursor) -> String {
    format!("{}.{}", cursor.received_at, cursor.message_id.0)
}

fn decode_cursor(cursor: &str) -> Result<SearchCursor, CommandError> {
    let (received_at, message_id) = cursor.split_once('.').ok_or(CommandError::InvalidSearch)?;
    Ok(SearchCursor {
        received_at: received_at
            .parse()
            .map_err(|_| CommandError::InvalidSearch)?,
        message_id: MessageId(
            message_id
                .parse()
                .map_err(|_| CommandError::InvalidSearch)?,
        ),
    })
}

fn encode_unified_cursor(cursor: PageCursor) -> String {
    format!(
        "{}.{}.{}",
        cursor.received_at, cursor.account_id.0, cursor.message_id.0
    )
}

fn decode_unified_cursor(cursor: &str) -> Result<PageCursor, CommandError> {
    let mut parts = cursor.split('.');
    let (Some(received_at), Some(account_id), Some(message_id), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(CommandError::InvalidSearch);
    };
    Ok(PageCursor {
        received_at: received_at
            .parse()
            .map_err(|_| CommandError::InvalidSearch)?,
        account_id: AccountId(
            account_id
                .parse()
                .map_err(|_| CommandError::InvalidSearch)?,
        ),
        message_id: MessageId(
            message_id
                .parse()
                .map_err(|_| CommandError::InvalidSearch)?,
        ),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn search_mail(
    request: SearchRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<SearchResponse, CommandError> {
    let engine = mail.engine();
    run_search(engine, request).await
}

#[tauri::command]
#[specta::specta]
pub async fn search_all_mail(
    request: UnifiedSearchRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<UnifiedSearchResponse, CommandError> {
    let engine = mail.engine();
    run_unified_search(engine, request).await
}

/// Recreates the account's search index from its stored messages. The index is
/// disposable; this repairs one that was lost or damaged.
#[tauri::command]
#[specta::specta]
pub async fn rebuild_search_index(
    account_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    rebuild_index(engine, account_id).await
}

async fn rebuild_index(engine: &Engine, account_id: u32) -> Result<(), CommandError> {
    Ok(engine.rebuild_search_index(AccountId(account_id)).await?)
}

async fn run_unified_search(
    engine: &Engine,
    request: UnifiedSearchRequest,
) -> Result<UnifiedSearchResponse, CommandError> {
    if !(1..MAX_SEARCH_RESULTS).contains(&request.limit)
        || request.query.chars().count() > MAX_QUERY_CHARACTERS
    {
        return Err(CommandError::InvalidSearch);
    }
    let after = request
        .after
        .as_deref()
        .map(decode_unified_cursor)
        .transpose()?;
    let results = engine
        .search_unified(
            &request.query,
            &SearchFilters {
                conversations: true,
                ..SearchFilters::default()
            },
            request.limit,
            request.unread_only,
            after,
        )
        .await?;
    let complete = results
        .coverage
        .iter()
        .all(|(_, coverage)| *coverage == hotkey_engine::SyncCoverage::Complete);
    Ok(UnifiedSearchResponse {
        more_available: results.older.is_some(),
        next: results.older.map(encode_unified_cursor),
        hits: results
            .hits
            .into_iter()
            .map(|hit| UnifiedSearchHit {
                account_id: hit.account_id.0,
                message: Message::from(hit.message),
            })
            .collect(),
        coverage: results
            .coverage
            .into_iter()
            .map(|(account_id, coverage)| AccountCoverage {
                account_id: account_id.0,
                coverage: coverage.into(),
            })
            .collect(),
        complete,
    })
}

async fn run_search(
    engine: &Engine,
    request: SearchRequest,
) -> Result<SearchResponse, CommandError> {
    if !(1..MAX_SEARCH_RESULTS).contains(&request.limit)
        || request.query.chars().count() > MAX_QUERY_CHARACTERS
    {
        return Err(CommandError::InvalidSearch);
    }
    let after = request.after.as_deref().map(decode_cursor).transpose()?;
    let results = engine
        .search_page(
            AccountId(request.account_id),
            &request.query,
            // One extra row tells whether more matches exist than are shown.
            request.limit + 1,
            request.unread_only,
            after,
        )
        .await?;
    let mut messages = results.messages;
    let page_size = usize::try_from(request.limit).unwrap_or(usize::MAX);
    let more_available = messages.len() > page_size;
    messages.truncate(page_size);
    let next = messages
        .last()
        .filter(|_| more_available)
        .map(|last| encode_cursor(SearchCursor::after(last)));
    Ok(SearchResponse {
        messages: messages.into_iter().map(Message::from).collect(),
        complete: results.coverage == hotkey_engine::SyncCoverage::Complete,
        coverage: results.coverage.into(),
        more_available,
        next,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::engine_with_mail;

    fn request(account_id: u32, query: &str, limit: u32) -> SearchRequest {
        SearchRequest {
            account_id,
            query: query.into(),
            limit,
            unread_only: false,
            after: None,
        }
    }

    #[tokio::test]
    async fn search_finds_messages_of_the_requested_account_only()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3), (2, 2)]).await?;

        let found = run_search(&mail.engine, request(1, "subject 2", 10))
            .await
            .map_err(|_| "the search")?;

        assert_eq!(found.messages.len(), 1);
        assert_eq!(found.messages[0].id, 2);
        let in_other_account = run_search(&mail.engine, request(2, "subject 3", 10))
            .await
            .map_err(|_| "the search")?;
        assert!(in_other_account.messages.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn results_say_whether_the_mailbox_is_fully_downloaded()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2)]).await?;

        let found = run_search(&mail.engine, request(1, "subject", 10))
            .await
            .map_err(|_| "the search")?;

        // Seeded mail never went through a synchronization pass.
        assert!(!found.complete);
        assert!(matches!(found.coverage, MailCoverage::NotStarted));
        assert!(!found.more_available);
        Ok(())
    }

    #[tokio::test]
    async fn a_full_page_says_when_more_matches_exist() -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 5)]).await?;

        let first = run_search(&mail.engine, request(1, "subject", 3))
            .await
            .map_err(|_| "the search")?;
        let all = run_search(&mail.engine, request(1, "subject", 5))
            .await
            .map_err(|_| "the search")?;

        assert_eq!(first.messages.len(), 3);
        assert!(first.more_available);
        assert_eq!(all.messages.len(), 5);
        assert!(!all.more_available);
        Ok(())
    }

    #[tokio::test]
    async fn show_more_continues_with_older_matches_until_the_end()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 5)]).await?;

        let first = run_search(&mail.engine, request(1, "subject", 2))
            .await
            .map_err(|_| "the search")?;
        let second = run_search(
            &mail.engine,
            SearchRequest {
                after: first.next.clone(),
                ..request(1, "subject", 2)
            },
        )
        .await
        .map_err(|_| "the search")?;
        let third = run_search(
            &mail.engine,
            SearchRequest {
                after: second.next.clone(),
                ..request(1, "subject", 2)
            },
        )
        .await
        .map_err(|_| "the search")?;

        let ids = |response: &SearchResponse| -> Vec<u32> {
            response.messages.iter().map(|message| message.id).collect()
        };
        assert_eq!(ids(&first), [1, 2]);
        assert_eq!(ids(&second), [3, 4]);
        assert_eq!(ids(&third), [5]);
        assert!(first.next.is_some() && second.next.is_some());
        assert!(third.next.is_none() && !third.more_available);
        Ok(())
    }

    #[tokio::test]
    async fn a_malformed_cursor_is_an_invalid_search() -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1)]).await?;
        for after in ["", "x", "1.", "a.b", "1.2.3"] {
            let result = run_search(
                &mail.engine,
                SearchRequest {
                    after: Some(after.into()),
                    ..request(1, "subject", 10)
                },
            )
            .await;
            assert!(
                matches!(result, Err(CommandError::InvalidSearch)),
                "{after:?}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn invalid_requests_and_unknown_accounts_fail_with_typed_errors()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1)]).await?;
        let too_long = "a".repeat(MAX_QUERY_CHARACTERS + 1);

        for rejected in [
            request(1, "subject", 0),
            request(1, "subject", 100),
            request(1, &too_long, 10),
        ] {
            assert!(matches!(
                run_search(&mail.engine, rejected).await,
                Err(CommandError::InvalidSearch)
            ));
        }
        assert!(matches!(
            run_search(&mail.engine, request(99, "subject", 10)).await,
            Err(CommandError::UnknownAccount)
        ));
        assert!(matches!(
            rebuild_index(&mail.engine, 99).await,
            Err(CommandError::UnknownAccount)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn text_without_a_word_finds_nothing_instead_of_failing()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2)]).await?;

        let found = run_search(&mail.engine, request(1, "\" - *", 10))
            .await
            .map_err(|_| "the search")?;

        assert!(found.messages.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn unread_searches_skip_read_messages() -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2)]).await?;
        let mark_read = hotkey_engine::Command {
            target: hotkey_engine::MessageTarget {
                account_id: AccountId(1),
                message_id: hotkey_engine::MessageId(1),
            },
            change: hotkey_engine::Change::SetUnread(false),
        };
        assert!(matches!(
            mail.engine.execute(mark_read).await?,
            hotkey_engine::Outcome::Recorded { .. }
        ));

        let unread = run_search(
            &mail.engine,
            SearchRequest {
                unread_only: true,
                ..request(1, "subject", 10)
            },
        )
        .await
        .map_err(|_| "the search")?;

        assert_eq!(unread.messages.len(), 1);
        assert_eq!(unread.messages[0].id, 2);
        Ok(())
    }

    fn unified_request(query: &str, limit: u32) -> UnifiedSearchRequest {
        UnifiedSearchRequest {
            query: query.into(),
            limit,
            unread_only: false,
            after: None,
        }
    }

    #[tokio::test]
    async fn a_unified_search_merges_accounts_newest_first()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2), (2, 2)]).await?;

        let found = run_unified_search(&mail.engine, unified_request("subject", 10))
            .await
            .map_err(|_| "the unified search")?;

        let order: Vec<(u32, u32)> = found
            .hits
            .iter()
            .map(|hit| (hit.account_id, hit.message.id))
            .collect();
        assert_eq!(order, [(2, 1), (1, 1), (2, 2), (1, 2)]);
        assert_eq!(found.coverage.len(), 2);
        assert!(!found.complete);
        assert!(!found.more_available && found.next.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn unified_pages_continue_across_accounts_without_repeats()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3), (2, 2)]).await?;
        let mut after = None;
        let mut seen = Vec::new();

        loop {
            let page = run_unified_search(
                &mail.engine,
                UnifiedSearchRequest {
                    after: after.take(),
                    ..unified_request("subject", 2)
                },
            )
            .await
            .map_err(|_| "the unified search")?;
            seen.extend(page.hits.iter().map(|hit| (hit.account_id, hit.message.id)));
            assert_eq!(page.more_available, page.next.is_some());
            after = page.next;
            if after.is_none() {
                break;
            }
        }

        assert_eq!(seen, [(2, 1), (1, 1), (2, 2), (1, 2), (1, 3)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_unified_search_finds_only_matching_messages_of_any_account()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3), (2, 2)]).await?;

        let found = run_unified_search(&mail.engine, unified_request("subject 2", 10))
            .await
            .map_err(|_| "the unified search")?;

        let accounts: Vec<u32> = found.hits.iter().map(|hit| hit.account_id).collect();
        assert_eq!(accounts, [2, 1]);
        Ok(())
    }

    #[tokio::test]
    async fn a_unified_search_reads_the_same_filter_words_as_one_account()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2), (2, 2)]).await?;

        let found = run_unified_search(
            &mail.engine,
            unified_request("subject from:sender2@example.test", 10),
        )
        .await
        .map_err(|_| "the unified search")?;
        let missing_mailbox = run_unified_search(
            &mail.engine,
            unified_request("subject in:NoSuchMailbox", 10),
        )
        .await
        .map_err(|_| "the unified search")?;

        let order: Vec<(u32, u32)> = found
            .hits
            .iter()
            .map(|hit| (hit.account_id, hit.message.id))
            .collect();
        assert_eq!(order, [(2, 2), (1, 2)]);
        assert!(missing_mailbox.hits.is_empty());
        assert_eq!(missing_mailbox.coverage.len(), 2);
        Ok(())
    }

    #[tokio::test]
    async fn an_unread_unified_search_skips_read_messages_of_every_account()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1), (2, 1)]).await?;
        let mark_read = hotkey_engine::Command {
            target: hotkey_engine::MessageTarget {
                account_id: AccountId(2),
                message_id: hotkey_engine::MessageId(1),
            },
            change: hotkey_engine::Change::SetUnread(false),
        };
        assert!(matches!(
            mail.engine.execute(mark_read).await?,
            hotkey_engine::Outcome::Recorded { .. }
        ));

        let unread = run_unified_search(
            &mail.engine,
            UnifiedSearchRequest {
                unread_only: true,
                ..unified_request("subject", 10)
            },
        )
        .await
        .map_err(|_| "the unified search")?;

        let accounts: Vec<u32> = unread.hits.iter().map(|hit| hit.account_id).collect();
        assert_eq!(accounts, [1]);
        Ok(())
    }

    #[tokio::test]
    async fn invalid_unified_requests_fail_with_a_typed_error()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1)]).await?;
        let too_long = "a".repeat(MAX_QUERY_CHARACTERS + 1);

        let mut rejected = vec![
            unified_request("subject", 0),
            unified_request("subject", 100),
            unified_request(&too_long, 10),
        ];
        for after in ["", "x", "1.2", "a.b.c", "1.2.3.4", "1..3"] {
            rejected.push(UnifiedSearchRequest {
                after: Some(after.into()),
                ..unified_request("subject", 10)
            });
        }
        for request in rejected {
            assert!(matches!(
                run_unified_search(&mail.engine, request).await,
                Err(CommandError::InvalidSearch)
            ));
        }
        Ok(())
    }

    #[test]
    fn unified_requests_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let request: UnifiedSearchRequest = serde_json::from_str(
            r#"{"query":"report","limit":25,"unreadOnly":true,"after":"-5.2.7"}"#,
        )?;
        assert_eq!(request.limit, 25);
        assert!(request.unread_only);
        let cursor =
            decode_unified_cursor("-5.2.7").map_err(|_| serde::de::Error::custom("cursor"))?;
        assert_eq!(encode_unified_cursor(cursor), "-5.2.7");
        let with_account = serde_json::from_str::<UnifiedSearchRequest>(
            r#"{"accountId":2,"query":"x","limit":25,"unreadOnly":false,"after":null}"#,
        );
        assert!(with_account.is_err());
        Ok(())
    }

    #[test]
    fn requests_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let request: SearchRequest = serde_json::from_str(
            r#"{"accountId":2,"query":"report","limit":25,"unreadOnly":true,"after":null}"#,
        )?;
        assert_eq!((request.account_id, request.limit), (2, 25));
        assert!(request.unread_only);
        let unknown_field = serde_json::from_str::<SearchRequest>(
            r#"{"accountId":2,"query":"x","limit":25,"unreadOnly":false,"after":null,"x":1}"#,
        );
        assert!(unknown_field.is_err());
        Ok(())
    }
}
