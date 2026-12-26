//! Conversation lists: one row per thread, for one account's mailbox or for every
//! account's Inbox together, plus unread counts.
//!
//! Lists are keyset pages, read from the newest towards older mail. A conversation sits
//! at the position of its newest message in the listed mailbox, ordered by arrival time,
//! then account, then message ID, so a cross-account page is each account's rows merged
//! in that one order and stays stable while synchronization adds mail.
use std::sync::Arc;

use crate::store::{AccountStore, ConversationRecord, ListedMailbox, MailboxUnread};
use crate::{
    AccountId, Category, Engine, Error, Mailbox, MailboxId, MailboxKind, MessageId, MessageSummary,
    PageCursor, PageRequest, Role, SyncCoverage, ThreadId,
};

/// A thread as a list row shows it. Message content: no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Conversation {
    pub account_id: AccountId,
    pub thread_id: ThreadId,
    /// The thread's newest message in the listed mailbox.
    pub latest: MessageSummary,
    /// Every message of the thread, whichever mailbox it is in.
    pub message_count: u32,
    /// How many of the thread's messages are unread.
    pub unread_count: u32,
}

impl Conversation {
    pub(crate) fn cursor(&self) -> PageCursor {
        PageCursor {
            received_at: self.latest.received_at,
            account_id: self.account_id,
            message_id: self.latest.id,
        }
    }
}

/// One page of conversations, newest first.
pub struct ConversationPage {
    pub conversations: Vec<Conversation>,
    /// Conversations in the whole list, all pages together.
    pub total: u32,
    /// How much of the listed accounts' mail is downloaded: the least complete one of a
    /// unified list. A list that covers no account is complete.
    pub coverage: SyncCoverage,
    /// The cursor for the next (older) page, if there is one.
    pub older: Option<PageCursor>,
}

/// What a conversation list covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationScope<'a> {
    /// One account's mailbox; the Inbox when `mailbox` is `None`. A label also lists
    /// the labels nested under it (`a` lists `a/b`), and an inbox category lists only
    /// the Inbox mail that carries it.
    Mailbox {
        account: AccountId,
        mailbox: Option<MailboxId>,
    },
    /// One account's label by path, such as `Clients` for a folder that exists only
    /// because `Clients/Acme` does: everything in the label and in the labels below it.
    Folder { account: AccountId, path: &'a str },
    /// One inbox category from every readable account that has it, merged.
    UnifiedCategory(Category),
    /// The Inbox of every account that can be read, merged.
    UnifiedInbox,
    /// The same role from every readable account, omitting accounts without it.
    UnifiedRole(Role),
    /// The reminded conversations of every readable account, soonest due first. The list
    /// is a single page of at most 200 rows, whatever page is asked for; its total counts
    /// every one.
    Reminders,
}

/// How many conversations of one mailbox have unread mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MailboxUnreadCount {
    pub mailbox: MailboxId,
    pub conversations: u32,
}

/// One account whose conversations are being listed.
struct Source {
    account: AccountId,
    store: Arc<AccountStore>,
    listed: ListedMailbox,
}

impl Engine {
    /// One page of conversations, newest first unless the scope says otherwise.
    ///
    /// An account whose mail cannot be opened, or that cannot read mail, is left
    /// out of a unified page; a single-account page reports why instead.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `MailboxNotFound` when the mailbox
    /// does not exist or no label has the path or sits below it, `InvalidPage` for a
    /// cursor from another account on a single-account list, or `SourceUnavailable`.
    pub async fn conversation_page(
        &self,
        scope: ConversationScope<'_>,
        request: PageRequest,
    ) -> Result<ConversationPage, Error> {
        let sources = match scope {
            ConversationScope::Mailbox { account, mailbox } => {
                let listed = mailbox.map_or(ListedMailbox::Inbox, ListedMailbox::Specific);
                vec![self.only_source(account, listed, request)?]
            }
            ConversationScope::Folder { account, path } => {
                vec![self.only_source(account, ListedMailbox::Folder(path.to_owned()), request)?]
            }
            ConversationScope::UnifiedInbox => self.readable_inboxes(),
            ConversationScope::UnifiedCategory(category) => {
                let kind = MailboxKind::Category(category);
                self.sources_with(|mailbox| mailbox.kind == kind).await
            }
            ConversationScope::UnifiedRole(role) => {
                self.sources_with(|mailbox| mailbox.role == Some(role))
                    .await
            }
            ConversationScope::Reminders => {
                return self.reminder_page(request.is_unread_only()).await;
            }
        };
        assemble_page(&sources, request).await
    }

    /// For each mailbox of the account with unread mail, how many conversations
    /// have some. Mailboxes with none are not listed.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn unread_counts(
        &self,
        account: AccountId,
    ) -> Result<Vec<MailboxUnreadCount>, Error> {
        let counts = self.readable(account)?.unread_conversations().await?;
        Ok(counts
            .into_iter()
            .map(
                |MailboxUnread {
                     mailbox,
                     conversations,
                 }| MailboxUnreadCount {
                    mailbox,
                    conversations,
                },
            )
            .collect())
    }

    /// The mail of the one account a list or search covers. A position from another
    /// account is refused before the account is looked up.
    pub(crate) fn readable_at(
        &self,
        account: AccountId,
        position_account: Option<AccountId>,
    ) -> Result<Arc<AccountStore>, Error> {
        if position_account.is_some_and(|position| position != account) {
            return Err(Error::InvalidPage);
        }
        self.readable(account)
    }

    /// The source of a list that covers one account.
    fn only_source(
        &self,
        account: AccountId,
        listed: ListedMailbox,
        request: PageRequest,
    ) -> Result<Source, Error> {
        Ok(Source {
            account,
            store: self.readable_at(account, request.after().map(|cursor| cursor.account_id))?,
            listed,
        })
    }

    /// Every readable account's first mailbox that `is_listed` accepts. An account
    /// without one is left out, and so is one that cannot read its mailboxes, like one
    /// that cannot read mail at all.
    async fn sources_with(&self, is_listed: impl Fn(&Mailbox) -> bool) -> Vec<Source> {
        let mut selected = Vec::new();
        for mut source in self.readable_inboxes() {
            let Ok(mailboxes) = source.store.mailboxes().await else {
                continue;
            };
            if let Some(mailbox) = mailboxes.iter().find(|mailbox| is_listed(mailbox)) {
                source.listed = ListedMailbox::Specific(mailbox.id);
                selected.push(source);
            }
        }
        selected
    }

    fn readable_inboxes(&self) -> Vec<Source> {
        let Ok(accounts) = self.accounts.read() else {
            return Vec::new();
        };
        accounts
            .values()
            .filter(|open| open.account.capabilities.read_inbox)
            .filter_map(|open| {
                Some(Source {
                    account: open.account.id,
                    store: open.store.clone()?,
                    listed: ListedMailbox::Inbox,
                })
            })
            .collect()
    }
}

async fn assemble_page(
    sources: &[Source],
    request: PageRequest,
) -> Result<ConversationPage, Error> {
    let page_size = usize::try_from(request.limit()).map_err(|_| Error::InvalidPage)?;
    // One more row than the page holds tells whether older ones follow.
    let row_limit = i64::from(request.limit()) + 1;
    let mut conversations = Vec::new();
    let mut total: u32 = 0;
    for source in sources {
        let position = older_than(source.account, request.after());
        let slice = source
            .store
            .conversations(
                &source.listed,
                position,
                request.is_unread_only(),
                row_limit,
            )
            .await?
            .ok_or(Error::MailboxNotFound)?;
        total = total.saturating_add(slice.total);
        conversations.extend(
            slice
                .records
                .into_iter()
                .map(|record| conversation_of(source.account, record)),
        );
    }
    sort_newest_first(&mut conversations);
    let has_older = conversations.len() > page_size;
    conversations.truncate(page_size);
    let older = conversations
        .last()
        .filter(|_| has_older)
        .map(Conversation::cursor);
    let coverage = least_coverage(sources.iter().map(|source| &source.store)).await?;
    Ok(ConversationPage {
        conversations,
        total,
        coverage,
        older,
    })
}

/// The one order of every conversation list and search: arrival time, then account,
/// then message ID, newest first.
pub(crate) fn sort_newest_first(conversations: &mut [Conversation]) {
    conversations.sort_by_key(|conversation| std::cmp::Reverse(conversation.cursor()));
}

/// The least complete of `coverages`, or `Complete` when there are none.
pub(crate) fn least_complete(coverages: impl Iterator<Item = SyncCoverage>) -> SyncCoverage {
    coverages.min().unwrap_or(SyncCoverage::Complete)
}

/// The least complete coverage among the stores, or `Complete` when there are none.
pub(crate) async fn least_coverage(
    stores: impl Iterator<Item = &Arc<AccountStore>>,
) -> Result<SyncCoverage, Error> {
    let mut coverages = Vec::new();
    for store in stores {
        coverages.push(store.sync_coverage().await?);
    }
    Ok(least_complete(coverages.into_iter()))
}

pub(crate) fn conversation_of(account: AccountId, record: ConversationRecord) -> Conversation {
    Conversation {
        account_id: account,
        thread_id: record.latest.thread_id,
        message_count: record.message_count,
        unread_count: record.unread_count,
        latest: record.latest,
    }
}

/// The position in one account below which its rows are older than `after` in the
/// merged order; above every row when `after` is `None`.
///
/// An account stores no other account's mail, so its own ordering is by arrival
/// time and message ID. Conversations of different accounts that arrived at the
/// same instant are ordered by account, so against another account's cursor the
/// whole instant is either beyond the cursor or not, and the message ID bound says
/// which.
pub(crate) fn older_than(account: AccountId, after: Option<PageCursor>) -> PageCursor {
    let (received_at, message_id) = match after {
        None => (i64::MAX, MessageId(u32::MAX)),
        Some(cursor) => {
            let message_id = match account.cmp(&cursor.account_id) {
                std::cmp::Ordering::Less => MessageId(u32::MAX),
                std::cmp::Ordering::Equal => cursor.message_id,
                std::cmp::Ordering::Greater => MessageId(0),
            };
            (cursor.received_at, message_id)
        }
    };
    PageCursor {
        received_at,
        account_id: account,
        message_id,
    }
}
