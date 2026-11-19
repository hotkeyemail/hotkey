mod common;

use common::{TestEngine, TestResult, target};
use hotkey_engine::{AccountId, DraftPreview, Error, ReplyMode};

async fn two_accounts() -> Result<TestEngine, Box<dyn std::error::Error>> {
    TestEngine::new()
        .with_account(1, "Personal", 3)
        .await?
        .with_account(2, "Work", 3)
        .await
}

#[tokio::test]
async fn reply_preview_never_invents_addresses_or_overwrites_a_draft() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    let preview = engine.prepare_reply(target(1, 1), ReplyMode::Reply).await?;
    assert!(preview.draft.to.is_empty());
    assert!(preview.draft.subject.starts_with("Re: "));
    assert_eq!(preview.draft.account_id, Some(AccountId(1)));
    let draft = DraftPreview {
        account_id: Some(AccountId(1)),
        to: "recipient@example.test".into(),
        subject: "Keep this subject".into(),
        body: "Unsaved local editing".into(),
    };
    engine.update_draft(draft.clone())?;
    let preserved = engine
        .prepare_reply(target(2, 1), ReplyMode::Forward)
        .await?;
    assert!(preserved.draft == draft);
    assert!(matches!(
        engine.prepare_reply(target(2, 999), ReplyMode::Reply).await,
        Err(Error::MessageNotFound)
    ));
    assert!(engine.session()?.draft == draft);
    let discarded = engine.discard_draft()?;
    assert!(discarded.draft == DraftPreview::default());
    let forward = engine
        .prepare_reply(target(2, 1), ReplyMode::Forward)
        .await?;
    assert!(forward.draft.subject.starts_with("Fwd: "));
    assert!(TestEngine::new().engine.session()?.draft == DraftPreview::default());
    Ok(())
}

#[tokio::test]
async fn rejected_draft_updates_preserve_the_previous_preview() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    let draft = DraftPreview {
        subject: "Original".into(),
        ..DraftPreview::default()
    };
    engine.update_draft(draft.clone())?;
    let unknown_account = DraftPreview {
        account_id: Some(AccountId(99)),
        ..draft.clone()
    };
    assert!(matches!(
        engine.update_draft(unknown_account),
        Err(Error::UnknownAccount)
    ));
    let oversized = DraftPreview {
        body: "x".repeat(DraftPreview::MAX_BODY_BYTES + 1),
        ..draft.clone()
    };
    assert!(matches!(
        engine.update_draft(oversized),
        Err(Error::PreviewTooLarge)
    ));
    let oversized_header = DraftPreview {
        to: "x".repeat(DraftPreview::MAX_HEADER_BYTES + 1),
        ..draft.clone()
    };
    assert!(matches!(
        engine.update_draft(oversized_header),
        Err(Error::PreviewTooLarge)
    ));
    assert!(engine.session()?.draft == draft);
    Ok(())
}
