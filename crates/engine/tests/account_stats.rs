mod common;

use common::{FULL_ACCESS, TestEngine, TestResult, profile, synthetic_message};
use hotkey_engine::{AccountId, NewMailbox, Role};

const ACCOUNT: AccountId = AccountId(1);

fn mailbox(name: &str, role: Role) -> NewMailbox {
    NewMailbox {
        name: name.into(),
        role: Some(role),
        provider_ref: Some(name.to_uppercase()),
        ..NewMailbox::default()
    }
}

#[tokio::test]
async fn stats_count_all_mail_and_the_sent_and_spam_mailboxes() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Stats", FULL_ACCESS))
        .await?;
    let mailboxes = test
        .engine
        .add_mailboxes(
            ACCOUNT,
            &[
                mailbox("Inbox", Role::Inbox),
                mailbox("Sent", Role::Sent),
                mailbox("Spam", Role::Spam),
            ],
        )
        .await?;
    let (inbox, sent, spam) = (mailboxes[0], mailboxes[1], mailboxes[2]);
    let messages = [
        synthetic_message(1, "stats", &[inbox]),
        synthetic_message(2, "stats", &[inbox]),
        synthetic_message(3, "stats", &[sent]),
        // In two mailboxes at once, it still counts once in each role.
        synthetic_message(4, "stats", &[sent, inbox]),
        synthetic_message(5, "stats", &[spam]),
    ];
    test.engine.add_messages(ACCOUNT, &messages).await?;

    let stats = test.engine.account_stats(ACCOUNT).await?;

    assert_eq!(stats.received, 5);
    assert_eq!(stats.sent, 2);
    assert_eq!(stats.spam_caught, 1);
    Ok(())
}

#[tokio::test]
async fn an_account_without_such_mailboxes_counts_zero() -> TestResult {
    let test = TestEngine::new().with_account(1, "Plain", 3).await?;

    let stats = test.engine.account_stats(ACCOUNT).await?;

    assert_eq!((stats.received, stats.sent, stats.spam_caught), (3, 0, 0));
    Ok(())
}
