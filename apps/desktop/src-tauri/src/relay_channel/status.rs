use std::sync::Arc;

use hotkey_engine::AccountId;
use serde::Serialize;
use specta::Type;
use tokio::sync::watch;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RelayAvailability {
    NotConfigured,
    Off,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RelayAccountState {
    Connecting,
    Connected,
    Retrying,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RelayAccount {
    pub account_id: u32,
    pub state: RelayAccountState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RelaySnapshot {
    pub availability: RelayAvailability,
    pub accounts: Vec<RelayAccount>,
}

pub struct StatusBoard {
    sender: watch::Sender<RelaySnapshot>,
}

impl StatusBoard {
    pub fn new(availability: RelayAvailability) -> Arc<Self> {
        let (sender, _) = watch::channel(RelaySnapshot {
            availability,
            accounts: Vec::new(),
        });
        Arc::new(Self { sender })
    }

    pub fn snapshot(&self) -> RelaySnapshot {
        self.sender.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<RelaySnapshot> {
        self.sender.subscribe()
    }

    pub fn set_availability(&self, availability: RelayAvailability) {
        self.sender.send_if_modified(|snapshot| {
            if snapshot.availability == availability {
                return false;
            }
            snapshot.availability = availability;
            snapshot.accounts.clear();
            true
        });
    }

    pub fn set_account(&self, account: AccountId, state: RelayAccountState) {
        self.sender.send_if_modified(|snapshot| {
            if snapshot.availability != RelayAvailability::On {
                return false;
            }
            match snapshot
                .accounts
                .binary_search_by_key(&account.0, |entry| entry.account_id)
            {
                Ok(index) if snapshot.accounts[index].state == state => false,
                Ok(index) => {
                    snapshot.accounts[index].state = state;
                    true
                }
                Err(index) => {
                    snapshot.accounts.insert(
                        index,
                        RelayAccount {
                            account_id: account.0,
                            state,
                        },
                    );
                    true
                }
            }
        });
    }

    pub fn remove_account(&self, account: AccountId) {
        self.sender.send_if_modified(|snapshot| {
            let before = snapshot.accounts.len();
            snapshot
                .accounts
                .retain(|entry| entry.account_id != account.0);
            snapshot.accounts.len() != before
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(board: &StatusBoard) -> Vec<(u32, RelayAccountState)> {
        board
            .snapshot()
            .accounts
            .into_iter()
            .map(|entry| (entry.account_id, entry.state))
            .collect()
    }

    #[test]
    fn accounts_are_kept_in_order_and_only_real_changes_notify() {
        let board = StatusBoard::new(RelayAvailability::On);
        let mut receiver = board.subscribe();
        receiver.mark_unchanged();

        board.set_account(AccountId(3), RelayAccountState::Connecting);
        board.set_account(AccountId(1), RelayAccountState::Connected);
        assert!(receiver.has_changed().expect("open"));
        receiver.mark_unchanged();
        assert_eq!(
            states(&board),
            [
                (1, RelayAccountState::Connected),
                (3, RelayAccountState::Connecting)
            ]
        );

        board.set_account(AccountId(1), RelayAccountState::Connected);
        board.remove_account(AccountId(9));
        assert!(!receiver.has_changed().expect("open"), "nothing changed");

        board.set_account(AccountId(3), RelayAccountState::Retrying);
        board.remove_account(AccountId(1));
        assert_eq!(states(&board), [(3, RelayAccountState::Retrying)]);
    }

    #[test]
    fn turning_the_relay_off_clears_accounts_and_ignores_late_reports() {
        let board = StatusBoard::new(RelayAvailability::On);
        board.set_account(AccountId(1), RelayAccountState::Connected);

        board.set_availability(RelayAvailability::Off);
        assert!(board.snapshot().accounts.is_empty());

        board.set_account(AccountId(1), RelayAccountState::Connecting);
        assert!(board.snapshot().accounts.is_empty());
        assert_eq!(board.snapshot().availability, RelayAvailability::Off);

        board.set_availability(RelayAvailability::On);
        board.set_account(AccountId(1), RelayAccountState::Connecting);
        assert_eq!(states(&board), [(1, RelayAccountState::Connecting)]);
    }

    #[test]
    fn the_snapshot_serializes_with_tagged_kinds() {
        let board = StatusBoard::new(RelayAvailability::On);
        board.set_account(AccountId(2), RelayAccountState::Retrying);
        let json = serde_json::to_value(board.snapshot()).expect("serializable");
        assert_eq!(
            json,
            serde_json::json!({
                "availability": {"kind": "on"},
                "accounts": [{"accountId": 2, "state": {"kind": "retrying"}}],
            })
        );
    }
}
