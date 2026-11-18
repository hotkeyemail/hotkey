mod common;

use std::collections::BTreeSet;

use common::{FULL_ACCESS, TestEngine, TestResult, profile, synthetic_message, target};
use hotkey_engine::{
    AccountId, Capabilities, Change, Command, Engine, Error, Folder, MessageId, Outcome,
    PagePosition, PageRequest,
};

fn first_page() -> Result<PageRequest, Error> {
    PageRequest::newest(10)
}

#[tokio::test]
async fn accounts_keep_their_own_mail() -> TestResult {
    let test = TestEngine::new()
        .with_account(1, "Personal", 4)
        .await?
        .with_account(2, "Work", 2)
        .await?;
    let engine = &test.engine;

    let personal = engine.inbox(AccountId(1), first_page()?).await?;
    let work = engine.inbox(AccountId(2), first_page()?).await?;
    assert_eq!((personal.total, work.total), (4, 2));
    assert_ne!(personal.messages[0].sender, work.messages[0].sender);
    assert!(matches!(
        engine.inbox(AccountId(3), first_page()?).await,
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        engine.message(AccountId(2), MessageId(3)).await,
        Err(Error::MessageNotFound)
    ));
    Ok(())
}

#[tokio::test]
async fn a_cursor_from_another_account_is_rejected() -> TestResult {
    let test = TestEngine::new()
        .with_account(1, "Personal", 3)
        .await?
        .with_account(2, "Work", 3)
        .await?;
    let personal = test
        .engine
        .inbox(AccountId(1), PageRequest::newest(1)?)
        .await?;
    let cursor = personal.older.ok_or("personal has a second page")?;

    let result = test
        .engine
        .inbox(
            AccountId(2),
            PageRequest::new(PagePosition::OlderThan(cursor), 1)?,
        )
        .await;

    assert!(matches!(result, Err(Error::InvalidPage)));
    Ok(())
}

#[tokio::test]
async fn mail_survives_reopening_the_engine() -> TestResult {
    let test = TestEngine::new().with_account(1, "Personal", 3).await?;
    let archive = Command {
        target: target(1, 1),
        change: Change::Move(Folder::Archive),
    };
    let outcome = test.engine.execute(archive).await?;
    assert!(matches!(outcome, Outcome::Recorded { .. }));

    // A new engine over the same directory, as after quitting and relaunching.
    let relaunched = Engine::new(test.accounts_directory.clone());
    relaunched
        .open_account(AccountId(1), profile("Personal", FULL_ACCESS))
        .await?;
    let inbox = relaunched.inbox(AccountId(1), first_page()?).await?;
    assert_eq!(inbox.total, 2);
    let archived = relaunched.message(AccountId(1), MessageId(1)).await?;
    assert_eq!(archived.state.folder, Folder::Archive);
    assert_eq!(
        relaunched
            .unsent_work(AccountId(1))
            .await?
            .pending_operations,
        1
    );
    Ok(())
}

#[tokio::test]
async fn reopening_an_open_account_updates_its_profile_and_keeps_its_mail() -> TestResult {
    let test = TestEngine::new()
        .with_account(1, "old@example.test", 2)
        .await?;
    let engine = &test.engine;
    engine
        .open_account(AccountId(1), profile("new@example.test", FULL_ACCESS))
        .await?;

    let accounts = engine.accounts();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].label, "new@example.test");
    assert_eq!(engine.inbox(AccountId(1), first_page()?).await?.total, 2);
    Ok(())
}

#[tokio::test]
async fn capabilities_gate_reading_and_organizing() -> TestResult {
    let test = TestEngine::new();
    let engine = &test.engine;
    let restricted = Capabilities {
        read_inbox: false,
        organize: false,
        multi_membership: false,
    };
    engine
        .open_account(AccountId(4), profile("Restricted", restricted))
        .await?;
    engine
        .add_messages(AccountId(4), &[synthetic_message(1, "Restricted", &[])])
        .await?;

    assert!(matches!(
        engine.inbox(AccountId(4), first_page()?).await,
        Err(Error::ReadUnavailable)
    ));
    assert!(matches!(
        engine.message(AccountId(4), MessageId(1)).await,
        Err(Error::ReadUnavailable)
    ));
    let archive = Command {
        target: target(4, 1),
        change: Change::Move(Folder::Archive),
    };
    assert!(matches!(
        engine.execute(archive).await,
        Err(Error::OrganizeUnavailable)
    ));
    Ok(())
}

#[tokio::test]
async fn an_account_whose_storage_cannot_open_stays_listed_and_fails_visibly() -> TestResult {
    let test = TestEngine::new();
    // A file where the account's directory belongs makes its database unopenable.
    std::fs::create_dir_all(&test.accounts_directory)?;
    std::fs::write(test.accounts_directory.join("5"), b"not a directory")?;
    let engine = &test.engine;

    let opened = engine
        .open_account(AccountId(5), profile("Broken", FULL_ACCESS))
        .await;
    assert!(matches!(opened, Err(Error::SourceUnavailable)));
    assert_eq!(engine.accounts().len(), 1);
    assert!(matches!(
        engine.inbox(AccountId(5), first_page()?).await,
        Err(Error::SourceUnavailable)
    ));
    assert!(matches!(
        engine.unsent_work(AccountId(5)).await,
        Err(Error::SourceUnavailable)
    ));
    Ok(())
}

#[tokio::test]
async fn removing_an_account_deletes_its_mail_and_only_its_mail() -> TestResult {
    let test = TestEngine::new()
        .with_account(1, "Personal", 2)
        .await?
        .with_account(2, "Work", 2)
        .await?;
    let engine = &test.engine;

    engine.remove_account(AccountId(1)).await?;

    assert!(!test.accounts_directory.join("1").exists());
    assert!(matches!(
        engine.inbox(AccountId(1), first_page()?).await,
        Err(Error::UnknownAccount)
    ));
    assert_eq!(engine.inbox(AccountId(2), first_page()?).await?.total, 2);
    let remaining: Vec<AccountId> = engine.accounts().iter().map(|account| account.id).collect();
    assert_eq!(remaining, [AccountId(2)]);

    // Opening the same ID again starts from empty storage.
    engine
        .open_account(AccountId(1), profile("Personal", FULL_ACCESS))
        .await?;
    assert_eq!(engine.inbox(AccountId(1), first_page()?).await?.total, 0);
    Ok(())
}

#[tokio::test]
async fn the_sweep_deletes_only_mail_of_unknown_accounts() -> TestResult {
    let test = TestEngine::new()
        .with_account(1, "Kept", 1)
        .await?
        .with_account(2, "Removed while the app was closed", 1)
        .await?;
    // An unrelated directory the engine did not create must survive.
    std::fs::create_dir_all(test.accounts_directory.join("notes"))?;
    let directory = &test.accounts_directory;

    // `test.engine` stands for the previous launch; account 2's record was deleted
    // but its mail was not, as when the app quits during a removal.
    let relaunched = Engine::new(directory.clone());
    relaunched
        .open_account(AccountId(1), profile("Kept", FULL_ACCESS))
        .await?;
    let known = BTreeSet::from([AccountId(1)]);
    relaunched.remove_unknown_accounts(&known).await?;

    assert!(directory.join("1").exists());
    assert!(!directory.join("2").exists());
    assert!(directory.join("notes").exists());
    assert_eq!(
        relaunched.inbox(AccountId(1), first_page()?).await?.total,
        1
    );
    Ok(())
}

#[tokio::test]
async fn the_sweep_tolerates_a_missing_accounts_directory() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .remove_unknown_accounts(&BTreeSet::new())
        .await?;
    Ok(())
}
