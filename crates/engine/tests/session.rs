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
async fn temporary_stars_are_account_scoped_and_validate_targets() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    let first = target(1, 1);
    let second = target(2, 1);
    assert_eq!(engine.toggle_star(first).await?.stars, [first]);
    assert_eq!(engine.toggle_star(second).await?.stars, [first, second]);
    assert_eq!(engine.toggle_star(first).await?.stars, [second]);
    assert!(matches!(
        engine.toggle_star(target(99, 0)).await,
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        engine.toggle_star(target(1, 999)).await,
        Err(Error::MessageNotFound)
    ));
    assert_eq!(engine.session()?.stars, [second]);
    assert!(TestEngine::new().engine.session()?.stars.is_empty());
    Ok(())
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

#[tokio::test]
async fn temporary_star_storage_has_a_fixed_bound() -> TestResult {
    let test = TestEngine::new().with_account(1, "Bounded", 4097).await?;
    let engine = &test.engine;
    for message_id in 1..=4096 {
        engine.toggle_star(target(1, message_id)).await?;
    }
    assert!(matches!(
        engine.toggle_star(target(1, 4097)).await,
        Err(Error::PreviewTooLarge)
    ));
    engine.toggle_star(target(1, 1)).await?;
    assert_eq!(engine.toggle_star(target(1, 4097)).await?.stars.len(), 4096);
    Ok(())
}
