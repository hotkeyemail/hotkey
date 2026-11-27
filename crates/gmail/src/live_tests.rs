//! Opt-in checks against a real Gmail development account. Ordinary test runs
//! skip them; they never run in CI and need no credentials in the repository.
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use hotkey_engine::{
    RemoteLocation,
    provider::{
        ApplyResult, DraftSave, DraftSaveOutcome, MailProvider, Outgoing, ProviderError,
        ProviderFuture, RemoteDelta, RemoteOperation, SendOutcome,
    },
};
use serde::Deserialize;

use crate::{AccessToken, Gmail, SCOPE};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const ACCESS_TOKEN_VARIABLE: &str = "HOTKEY_GMAIL_LIVE_ACCESS_TOKEN";

/// A short-lived access token supplied by the developer for one run.
struct EnvironmentToken(String);

impl AccessToken for EnvironmentToken {
    fn access_token(&self) -> ProviderFuture<'_, String> {
        Box::pin(async { Ok(self.0.clone()) })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiveProfile {
    email_address: String,
}

/// Sends a synthetic message to the development account itself, finds it by its
/// `Message-ID`, stars it, marks it unread and finally moves it to Trash.
///
/// ```sh
/// HOTKEY_GMAIL_LIVE_ACCESS_TOKEN=… cargo test -p hotkey-gmail live_gmail -- --ignored --nocapture
/// ```
///
/// The token must be a current OAuth access token for a development account with
/// the `https://mail.google.com/` scope, for example one obtained with the
/// development client from docs/development.md through Google's OAuth tooling.
/// Access tokens expire within an hour; never commit one or put it in `.env`.
/// The check prints no address, subject or token. The message stays in the
/// account's Trash until Gmail empties it.
#[tokio::test]
#[ignore = "sends real mail and needs a Gmail development account's access token"]
async fn live_gmail_sends_finds_and_organizes() -> TestResult {
    let token = std::env::var(ACCESS_TOKEN_VARIABLE)
        .map_err(|_| format!("set {ACCESS_TOKEN_VARIABLE} to run this check"))?;
    let gmail = Gmail::new(Arc::new(EnvironmentToken(token)));
    let profile: LiveProfile = gmail
        .get("/profile".to_owned(), vec![], ProviderError::Failed)
        .await?;

    let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let rfc_message_id = format!("hotkey-live-{unique}@hotkey.invalid");
    let address = profile.email_address;
    let raw = format!(
        "From: {address}\r\nTo: {address}\r\nSubject: Hotkey live check {unique}\r\n\
         Message-ID: <{rfc_message_id}>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nSynthetic message from the Hotkey live check.\r\n"
    );
    let outcome = gmail
        .send(Outgoing {
            raw: raw.as_bytes(),
            thread: None,
        })
        .await?;
    let SendOutcome::Accepted {
        location: Some(sent),
    } = outcome
    else {
        return Err(format!("unexpected send outcome {outcome:?}").into());
    };
    assert_eq!(sent.scope, SCOPE);
    let reference = sent.reference;
    println!("sent message accepted");

    // Search indexing can lag delivery by a few seconds.
    let mut found = false;
    for _ in 0..30 {
        if gmail.find_sent(&rfc_message_id).await? {
            found = true;
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    assert!(found, "the sent message is found by its Message-ID");
    assert!(!gmail.find_sent("hotkey-live-absent@hotkey.invalid").await?);
    println!("sent message found by Message-ID");

    let location = RemoteLocation {
        scope: SCOPE.to_owned(),
        reference: reference.clone(),
    };
    let star_and_mark_unread = RemoteOperation {
        locations: vec![location.clone()],
        deltas: vec![
            RemoteDelta::AddMailbox("STARRED".to_owned()),
            RemoteDelta::SetUnread(true),
        ],
    };
    // Applying twice shows that a replay after a lost reply is harmless.
    for _ in 0..2 {
        assert_eq!(
            gmail.apply(&star_and_mark_unread).await?,
            ApplyResult::Applied
        );
    }
    let states = gmail
        .states(SCOPE, std::slice::from_ref(&reference))
        .await?;
    assert!(states[0].unread);
    assert!(states[0].mailboxes.iter().any(|label| label == "STARRED"));
    println!("starred and marked unread");

    let move_to_trash = RemoteOperation {
        locations: vec![location],
        deltas: vec![RemoteDelta::AddMailbox("TRASH".to_owned())],
    };
    assert_eq!(gmail.apply(&move_to_trash).await?, ApplyResult::Applied);
    let states = gmail
        .states(SCOPE, std::slice::from_ref(&reference))
        .await?;
    assert!(states[0].mailboxes.iter().any(|label| label == "TRASH"));
    println!("moved to Trash");
    Ok(())
}

/// Creates, updates, lists, reads and deletes a synthetic draft in the
/// development account. Run it like the check above; the draft is deleted at the
/// end, and nothing is printed except step names.
#[tokio::test]
#[ignore = "writes a real draft and needs a Gmail development account's access token"]
async fn live_gmail_stores_lists_reads_and_deletes_a_draft() -> TestResult {
    let token = std::env::var(ACCESS_TOKEN_VARIABLE)
        .map_err(|_| format!("set {ACCESS_TOKEN_VARIABLE} to run this check"))?;
    let gmail = Gmail::new(Arc::new(EnvironmentToken(token)));
    assert!(gmail.supports_drafts());

    let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let message = |body: &str| {
        format!(
            "To: draft-check@hotkey.invalid\r\nSubject: Hotkey draft check {unique}\r\n\
             Message-ID: <hotkey-draft-{unique}@hotkey.invalid>\r\nMIME-Version: 1.0\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n"
        )
    };

    let first = message("First version of the synthetic draft.");
    let created = gmail
        .save_draft(DraftSave {
            raw: first.as_bytes(),
            thread: None,
            replaces: None,
        })
        .await?;
    let DraftSaveOutcome::Saved(created) = created else {
        return Err("creating a draft reported it gone".into());
    };
    println!("draft created");

    // Everything after creation runs before cleanup so a failure still deletes it.
    let checked =
        check_created_draft(&gmail, &created.reference, &created.revision, &message).await;
    gmail.delete_draft(&created.reference).await?;
    // Deleting twice shows that a replay after a lost reply is harmless.
    gmail.delete_draft(&created.reference).await?;
    println!("draft deleted");
    checked?;

    assert!(gmail.read_draft(&created.reference).await?.is_none());
    let replacement = message("Replacement for a draft that is gone.");
    let outcome = gmail
        .save_draft(DraftSave {
            raw: replacement.as_bytes(),
            thread: None,
            replaces: Some(&created.reference),
        })
        .await?;
    assert_eq!(outcome, DraftSaveOutcome::Gone);
    println!("updating a deleted draft reports it gone");
    Ok(())
}

async fn check_created_draft(
    gmail: &Gmail,
    reference: &str,
    first_revision: &str,
    message: &dyn Fn(&str) -> String,
) -> TestResult {
    let second = message("Second version of the synthetic draft.");
    let updated = gmail
        .save_draft(DraftSave {
            raw: second.as_bytes(),
            thread: None,
            replaces: Some(reference),
        })
        .await?;
    let DraftSaveOutcome::Saved(updated) = updated else {
        return Err("updating a draft reported it gone".into());
    };
    assert_eq!(updated.reference, reference);
    assert_ne!(
        updated.revision, first_revision,
        "an update changes the revision"
    );
    println!("draft updated");

    let listed = gmail.list_drafts().await?;
    assert!(
        listed.contains(&updated),
        "the list holds the current revision"
    );
    println!("draft listed");

    let content = gmail
        .read_draft(reference)
        .await?
        .ok_or("the draft is readable")?;
    assert_eq!(content.draft, updated);
    let text = String::from_utf8(content.raw)?;
    assert!(text.contains("Second version of the synthetic draft."));
    println!("draft read back");
    Ok(())
}
