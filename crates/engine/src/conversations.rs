//! Conversation lists: one row per thread, for one account's mailbox or for every
//! account's Inbox together, plus unread counts.
//!
//! Lists are keyset pages like message pages. A conversation sits at the position
//! of its newest message in the listed mailbox, ordered by arrival time, then
//! account, then message ID, so a cross-account page is each account's rows merged
//! in that one order and stays stable while synchronization adds mail.
use std::sync::Arc;

use crate::store::{
    AccountStore, ConversationRecord, ConversationWalk, ListedMailbox, MailboxUnread,
};
use crate::{
    AccountId, Category, Engine, Error, Mailbox, MailboxId, MailboxKind, MessageId, MessageSummary,
    PageCursor, PagePosition, PageRequest, Role, SyncCoverage, ThreadId,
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
    /// The cursor for the previous (newer) page, if there is one.
    pub newer: Option<PageCursor>,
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
        let store = self.readable(account)?;
        let mut counts = store.unread_conversations().await?;
        for (mailbox, conversations) in store.provider_unread_conversations().await? {
            if let Some(count) = counts.iter_mut().find(|count| count.mailbox == mailbox) {
                count.conversations = conversations;
            } else if conversations > 0 {
                counts.push(MailboxUnread {
                    mailbox,
                    conversations,
                });
            }
        }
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
            store: self.readable_at(account, request.cursor_account())?,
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
    let unread_only = request.is_unread_only();

    let mut position = request.position();
    let mut candidates = gather(sources, position, unread_only, page_size + 1).await?;
    if let PagePosition::NewerThan(_) = position {
        let reached_newest = candidates.rows.len() <= page_size;
        if reached_newest {
            // Going back reached the start: show a full first page rather than the
            // few conversations newer than the cursor.
            position = PagePosition::Newest;
            candidates = gather(sources, position, unread_only, page_size + 1).await?;
        }
    }
    let mut conversations = candidates.rows;
    // After a newer-than read this is a reversal.
    sort_newest_first(&mut conversations);
    let beyond_page = conversations.len() > page_size;

    let (has_older, has_newer) = match position {
        PagePosition::Newest => {
            conversations.truncate(page_size);
            (beyond_page, false)
        }
        PagePosition::OlderThan(_) => {
            conversations.truncate(page_size);
            // The cursor came from the newer neighbor, which is still listed unless
            // it has since left the mailbox; asking for it then lands on page one.
            (beyond_page, true)
        }
        PagePosition::NewerThan(_) => {
            // The rows are the nearest ones; the farthest candidate was only a probe.
            let keep_from = conversations.len().saturating_sub(page_size);
            conversations.drain(..keep_from);
            (true, beyond_page)
        }
    };
    let older = conversations
        .last()
        .filter(|_| has_older)
        .map(Conversation::cursor);
    let newer = conversations
        .first()
        .filter(|_| has_newer)
        .map(Conversation::cursor);
    let coverage = least_coverage(sources.iter().map(|source| &source.store)).await?;
    Ok(ConversationPage {
        conversations,
        total: candidates.total,
        coverage,
        older,
        newer,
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

/// Rows from every source beyond one position, and the lists' total.
struct Candidates {
    rows: Vec<Conversation>,
    total: u32,
}

/// Up to `limit` rows from each source beyond `position`, unordered between sources.
async fn gather(
    sources: &[Source],
    position: PagePosition,
    unread_only: bool,
    limit: usize,
) -> Result<Candidates, Error> {
    let limit = i64::try_from(limit).map_err(|_| Error::InvalidPage)?;
    let mut candidates = Candidates {
        rows: Vec::new(),
        total: 0,
    };
    for source in sources {
        let walk = walk_for(source.account, position);
        let slice = source
            .store
            .conversations(&source.listed, walk, unread_only, limit)
            .await?
            .ok_or(Error::MailboxNotFound)?;
        let total = match slice.mailbox {
            Some(mailbox) => source
                .store
                .provider_conversations(mailbox, unread_only)
                .await?
                .unwrap_or(slice.total),
            None => slice.total,
        };
        candidates.total = candidates.total.saturating_add(total);
        candidates.rows.extend(
            slice
                .records
                .into_iter()
                .map(|record| conversation_of(source.account, record)),
        );
    }
    Ok(candidates)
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

/// The walk one account performs for a page position of the merged order.
fn walk_for(account: AccountId, position: PagePosition) -> ConversationWalk {
    let older = |after| {
        let position = older_than(account, after);
        ConversationWalk::OlderThan {
            received_at: position.received_at,
            message_id: i64::from(position.message_id.0),
        }
    };
    match position {
        PagePosition::Newest => older(None),
        PagePosition::OlderThan(cursor) => older(Some(cursor)),
        PagePosition::NewerThan(cursor) => {
            let message_id = match account.cmp(&cursor.account_id) {
                std::cmp::Ordering::Greater => 0,
                std::cmp::Ordering::Equal => i64::from(cursor.message_id.0),
                std::cmp::Ordering::Less => i64::MAX,
            };
            ConversationWalk::NewerThan {
                received_at: cursor.received_at,
                message_id,
            }
        }
    }
}
