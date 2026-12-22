//! Transport for searching downloaded mail, in one account or all of them.
//!
//! The search runs in the engine over each account's local full-text index and never
//! touches the network. Query text is the person's own words: it is validated and
//! handed on, never logged, and never part of an error.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, MAX_SEARCH_RESULTS};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::{CommandError, MailCoverage};
use crate::conversations::{Conversation, decode_cursor, encode_cursor};

/// The longest query accepted, in characters. Longer text is a paste, not a search.
const MAX_QUERY_CHARACTERS: usize = 256;

/// Which mail a search reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SearchScope {
    /// One account's mail.
    #[serde(rename_all = "camelCase")]
    Account { account_id: u32 },
    /// Every readable account, merged.
    AllAccounts,
}

/// What to search for, and which page of the matches.
#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchRequest {
    scope: SearchScope,
    query: String,
    /// How many conversations to return, 1 to 99.
    limit: u32,
    /// Find only messages that are still unread.
    unread_only: bool,
    /// The `older` position of the previous page, to continue with older matches.
    /// `null` starts at the newest.
    after: Option<String>,
}

/// How much of one searched account's mail is downloaded.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountCoverage {
    account_id: u32,
    coverage: MailCoverage,
}

/// One page of found conversations and how much mail they were found in.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    /// Newest first. `latest` is the newest matching message; the counts cover the
    /// whole conversation.
    conversations: Vec<Conversation>,
    /// The least complete of `account_coverage`. Mail that is not downloaded yet
    /// cannot be found.
    coverage: MailCoverage,
    /// How much of each searched account's history is downloaded.
    account_coverage: Vec<AccountCoverage>,
    /// Send this as `after` for the next, older page; `null` on the last page.
    older: Option<String>,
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

async fn run_search(
    engine: &Engine,
    request: SearchRequest,
) -> Result<SearchResponse, CommandError> {
    if !(1..MAX_SEARCH_RESULTS).contains(&request.limit)
        || request.query.chars().count() > MAX_QUERY_CHARACTERS
    {
        return Err(CommandError::InvalidSearch);
    }
    let after = request
        .after
        .as_deref()
        .map(decode_cursor)
        .transpose()
        .map_err(|_| CommandError::InvalidSearch)?;
    let results = engine
        .search_conversations(
            (&request.scope).into(),
            &request.query,
            request.limit,
            request.unread_only,
            after,
        )
        .await
        .map_err(|error| match error {
            // The engine refuses a position from another account.
            hotkey_engine::Error::InvalidPage => CommandError::InvalidSearch,
            other => other.into(),
        })?;
    Ok(SearchResponse {
        conversations: results
            .conversations
            .into_iter()
            .map(Conversation::from)
            .collect(),
        coverage: results.coverage.into(),
        account_coverage: results
            .account_coverage
            .into_iter()
            .map(|(account_id, coverage)| AccountCoverage {
                account_id: account_id.0,
                coverage: coverage.into(),
            })
            .collect(),
        older: results.older.map(encode_cursor),
    })
}

impl From<&SearchScope> for hotkey_engine::SearchScope {
    fn from(scope: &SearchScope) -> Self {
        match scope {
            SearchScope::Account { account_id } => Self::Account(AccountId(*account_id)),
            SearchScope::AllAccounts => Self::AllAccounts,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::test_mail::{INBOX, engine_with_mail};

    const ALL: SearchScope = SearchScope::AllAccounts;

    fn account(account_id: u32) -> SearchScope {
        SearchScope::Account { account_id }
    }

    fn request(scope: SearchScope, query: &str, limit: u32) -> SearchRequest {
        SearchRequest {
            scope,
            query: query.into(),
            limit,
            unread_only: false,
            after: None,
        }
    }

    /// The response as the frontend receives it.
    async fn search(
        engine: &Engine,
        request: SearchRequest,
    ) -> Result<Value, Box<dyn std::error::Error>> {
        let response = run_search(engine, request)
            .await
            .map_err(|_| "the search")?;
        Ok(serde_json::to_value(response)?)
    }

    /// Each found conversation as `(account id, newest matching message id)`.
    fn found(response: &Value) -> Vec<(u64, u64)> {
        response["conversations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| Some((row["accountId"].as_u64()?, row["latest"]["id"].as_u64()?)))
            .collect()
    }

    #[tokio::test]
    async fn a_result_is_a_conversation_with_its_real_counts()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let message = |received_at, subject: &str, unread| hotkey_engine::NewMessage {
            received_at,
            sender: hotkey_engine::mime::Address {
                name: None,
                address: "sender@example.test".into(),
            },
            subject: subject.into(),
            body: "Synthetic body".into(),
            unread,
            mailboxes: vec![INBOX],
            provider_thread: Some("thread".into()),
            location: None,
            rfc_message_id: None,
            reply_headers: hotkey_engine::ReplyHeaders::default(),
        };
        mail.engine
            .add_messages(
                AccountId(1),
                &[message(1, "Budget", true), message(2, "Invoice", false)],
            )
            .await?;

        let response = search(&mail.engine, request(account(1), "invoice", 10)).await?;

        assert_eq!(found(&response), [(1, 2)]);
        assert_eq!(response["conversations"][0]["messageCount"], 2);
        assert_eq!(response["conversations"][0]["unreadCount"], 1);
        Ok(())
    }

    #[tokio::test]
    async fn one_account_and_all_accounts_answer_in_the_same_shape()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2), (2, 2)]).await?;

        let one = search(&mail.engine, request(account(2), "subject", 10)).await?;
        let all = search(&mail.engine, request(ALL, "subject", 10)).await?;

        assert_eq!(found(&one), [(2, 1), (2, 2)]);
        assert_eq!(found(&all), [(2, 1), (1, 1), (2, 2), (1, 2)]);
        // Seeded mail never went through a synchronization pass.
        assert_eq!(one["coverage"], "notStarted");
        assert_eq!(
            one["accountCoverage"],
            json!([{ "accountId": 2, "coverage": "notStarted" }])
        );
        assert_eq!(all["accountCoverage"].as_array().map(Vec::len), Some(2));
        assert_eq!(all["older"], Value::Null);
        Ok(())
    }

    #[tokio::test]
    async fn pages_continue_after_the_last_result_until_the_end()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3), (2, 2)]).await?;
        for (scope, pages) in [
            (account(1), vec![vec![(1, 1), (1, 2)], vec![(1, 3)]]),
            (
                ALL,
                vec![vec![(2, 1), (1, 1)], vec![(2, 2), (1, 2)], vec![(1, 3)]],
            ),
        ] {
            let mut after = None;
            let mut seen = Vec::new();
            loop {
                let response = search(
                    &mail.engine,
                    SearchRequest {
                        after: after.take(),
                        ..request(scope.clone(), "subject", 2)
                    },
                )
                .await?;
                seen.push(found(&response));
                after = response["older"].as_str().map(str::to_owned);
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(seen, pages);
        }
        Ok(())
    }

    #[tokio::test]
    async fn only_unread_matches_are_found_when_asked_for() -> Result<(), Box<dyn std::error::Error>>
    {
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

        let response = search(
            &mail.engine,
            SearchRequest {
                unread_only: true,
                ..request(account(1), "subject", 10)
            },
        )
        .await?;

        assert_eq!(found(&response), [(1, 2)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_malformed_or_foreign_position_is_an_invalid_search()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1), (2, 1)]).await?;
        // The last one is a well-formed position of another account.
        for after in ["", "x", "1.2", "a.b.c", "1.2.3.4", "1..3", "-1.2.1"] {
            let result = run_search(
                &mail.engine,
                SearchRequest {
                    after: Some(after.into()),
                    ..request(account(1), "subject", 10)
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
            request(account(1), "subject", 0),
            request(account(1), "subject", 100),
            request(ALL, &too_long, 10),
        ] {
            assert!(matches!(
                run_search(&mail.engine, rejected).await,
                Err(CommandError::InvalidSearch)
            ));
        }
        assert!(matches!(
            run_search(&mail.engine, request(account(99), "subject", 10)).await,
            Err(CommandError::UnknownAccount)
        ));
        assert!(matches!(
            rebuild_index(&mail.engine, 99).await,
            Err(CommandError::UnknownAccount)
        ));
        Ok(())
    }

    #[test]
    fn requests_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let request: SearchRequest = serde_json::from_str(
            r#"{"scope":{"kind":"account","accountId":2},"query":"report","limit":25,"unreadOnly":true,"after":null}"#,
        )?;
        assert_eq!(request.scope, account(2));
        assert_eq!(request.limit, 25);
        assert!(request.unread_only);
        let all: SearchRequest = serde_json::from_str(
            r#"{"scope":{"kind":"allAccounts"},"query":"x","limit":25,"unreadOnly":false,"after":"-5.2.7"}"#,
        )?;
        assert_eq!(all.scope, ALL);
        let unknown_field = serde_json::from_str::<SearchRequest>(
            r#"{"scope":{"kind":"allAccounts"},"query":"x","limit":25,"unreadOnly":false,"after":null,"x":1}"#,
        );
        assert!(unknown_field.is_err());
        Ok(())
    }
}
