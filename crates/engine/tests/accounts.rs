mod common;

use std::collections::BTreeSet;

use common::{
    FULL_ACCESS, TestEngine, TestResult, inbox_messages, profile, synthetic_message, target,
};
use hotkey_engine::{
    AccountId, Capabilities, Change, Command, Engine, Error, Folder, MessageId, Outcome,
};

#[tokio::test]
async fn accounts_keep_their_own_mail() -> TestResult {
    let test = TestEngine::new()
        .with_account(1, "Personal", 4)
        .await?
        .with_account(2, "Work", 2)
        .await?;
    let engine = &test.engine;

    let personal = inbox_messages(engine, AccountId(1)).await?;
    let work = inbox_messages(engine, AccountId(2)).await?;
    assert_eq!((personal.len(), work.len()), (4, 2));
    assert_ne!(personal[0].sender, work[0].sender);
    assert!(matches!(
        inbox_messages(engine, AccountId(3)).await,
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        engine.message(AccountId(2), MessageId(3)).await,
        Err(Error::MessageNotFound)
    ));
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
    let inbox = inbox_messages(&relaunched, AccountId(1)).await?;
    assert_eq!(inbox.len(), 2);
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
    assert_eq!(inbox_messages(engine, AccountId(1)).await?.len(), 2);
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
        inbox_messages(engine, AccountId(4)).await,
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
        inbox_messages(engine, AccountId(5)).await,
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
        inbox_messages(engine, AccountId(1)).await,
        Err(Error::UnknownAccount)
    ));
    assert_eq!(inbox_messages(engine, AccountId(2)).await?.len(), 2);
    let remaining: Vec<AccountId> = engine.accounts().iter().map(|account| account.id).collect();
    assert_eq!(remaining, [AccountId(2)]);

    // Opening the same ID again starts from empty storage.
    engine
        .open_account(AccountId(1), profile("Personal", FULL_ACCESS))
        .await?;
    assert_eq!(inbox_messages(engine, AccountId(1)).await?.len(), 0);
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
    assert_eq!(inbox_messages(&relaunched, AccountId(1)).await?.len(), 1);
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
