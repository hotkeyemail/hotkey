mod common;

use common::{FULL_ACCESS, TestEngine, TestResult, label_mailboxes, profile, synthetic_message};
use hotkey_engine::{AccountId, NewMessage};

const ACCOUNT: AccountId = AccountId(1);

#[tokio::test]
async fn suggestions_come_from_stored_mail_and_skip_trash() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", FULL_ACCESS))
        .await?;
    let mailboxes = test
        .engine
        .add_mailboxes(ACCOUNT, &label_mailboxes())
        .await?;
    let messages: Vec<NewMessage> = vec![
        synthetic_message(1, "Test", &[mailboxes[0]]),
        synthetic_message(2, "Test", &[mailboxes[1]]),
    ];
    test.engine.add_messages(ACCOUNT, &messages).await?;

    let people = test.engine.recipient_suggestions(ACCOUNT).await?;

    let addresses: Vec<&str> = people
        .iter()
        .map(|person| person.address.as_str())
        .collect();
    assert_eq!(addresses, ["sender1@test.example.test"]);
    Ok(())
}
