//! Typed organizing commands shared by every entry point (keyboard, menu, UI).
//!
//! The engine owns the rules: what a change does to a message's mailboxes on
//! providers with labels or with folders, how it is undone, and which accounts
//! allow it. Each account's store applies the result and records it for
//! synchronization in one transaction. A recorded command is saved locally; it
//! never implies that the provider has applied it.

use std::collections::BTreeSet;

use crate::{Engine, Error, MailboxId, MessageTarget, OperationId};

/// Where a message appears for organizing, derived from its mailboxes: Trash wins
/// over Spam, Spam over Inbox, and a message in none of them is archived. Moving a
/// message to `Inbox` is also how it is marked as not spam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Inbox,
    Archive,
    Trash,
    Spam,
}

/// The locally organizable state of one message, as the interface shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageState {
    pub folder: Folder,
    pub unread: bool,
    /// In the account's Starred mailbox or a colored-star mailbox.
    pub starred: bool,
}

/// One requested change. Each sets a value rather than toggling one, so a
/// repeated command changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Move(Folder),
    SetUnread(bool),
    /// Puts the message back in exactly these mailboxes. Undo uses it, so undoing
    /// a move also restores labels or folders the move removed.
    RestoreMailboxes(Vec<MailboxId>),
    /// Undo a particular recording. The engine owns the inverse and validates its target.
    Undo(OperationId),
    /// Stars or unstars, clearing colored-star memberships when unstarring. Only on
    /// providers with labels; folder providers keep stars as a flag, not a folder.
    SetStarred(bool),
    /// Applies a label: a mailbox without a role. Only on providers with labels.
    AddLabel(MailboxId),
    /// Removes a label. Only on providers with labels.
    RemoveLabel(MailboxId),
    /// Moves the message into one of the account's own mailboxes (a label or a
    /// folder without a role). With labels it leaves the Inbox, Spam and Trash and
    /// keeps its other labels; with folders it replaces the folder.
    MoveToMailbox(MailboxId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub target: MessageTarget,
    pub change: Change,
}

#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The message was already in the requested state; nothing was recorded.
    Unchanged,
    /// The change was saved locally and awaits synchronization.
    Recorded {
        operation_id: OperationId,
        undo: Command,
    },
    /// The recorded action was cancelled or a compensating action was queued.
    Undone,
}

/// One fact a pending operation sets, as synchronization will replay it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delta {
    AddMailbox(MailboxId),
    RemoveMailbox(MailboxId),
    SetUnread(bool),
}

/// The account's mailboxes with the roles that organizing relies on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RoleMailboxes {
    pub inbox: Option<MailboxId>,
    pub archive: Option<MailboxId>,
    pub trash: Option<MailboxId>,
    pub spam: Option<MailboxId>,
    pub starred: Option<MailboxId>,
    /// Color variants removed together with the Starred role when unstarring.
    pub colored_stars: BTreeSet<MailboxId>,
    /// Mailboxes with any other role (Sent, Drafts, All) or a kind (categories, colored
    /// stars). They are the provider's own, never labels a person applies.
    pub other_roles: BTreeSet<MailboxId>,
}

impl RoleMailboxes {
    pub fn folder_of(&self, membership: &BTreeSet<MailboxId>) -> Folder {
        let contains =
            |mailbox: Option<MailboxId>| mailbox.is_some_and(|id| membership.contains(&id));
        if contains(self.trash) {
            Folder::Trash
        } else if contains(self.spam) {
            Folder::Spam
        } else if contains(self.inbox) {
            Folder::Inbox
        } else {
            Folder::Archive
        }
    }

    pub fn is_starred(&self, membership: &BTreeSet<MailboxId>) -> bool {
        self.starred
            .is_some_and(|starred| membership.contains(&starred))
            || !self.colored_stars.is_disjoint(membership)
    }

    /// Whether `mailbox` is a label: a mailbox without a role.
    fn is_label(&self, mailbox: MailboxId) -> bool {
        let roles = [
            self.inbox,
            self.archive,
            self.trash,
            self.spam,
            self.starred,
        ];
        !roles.contains(&Some(mailbox)) && !self.other_roles.contains(&mailbox)
    }

    fn mailbox_for(&self, folder: Folder) -> Option<MailboxId> {
        match folder {
            Folder::Inbox => self.inbox,
            Folder::Archive => self.archive,
            Folder::Trash => self.trash,
            Folder::Spam => self.spam,
        }
    }
}

/// What organizing can change about a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Organizable {
    pub membership: BTreeSet<MailboxId>,
    pub unread: bool,
}

/// How the account's provider holds messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MembershipModel {
    /// Labels: a message can carry several. Moving adds and removes labels.
    Labels,
    /// Folders: a message is in exactly one. Moving replaces it.
    Folders,
}

impl MembershipModel {
    pub(crate) fn from_capabilities(capabilities: crate::Capabilities) -> Self {
        if capabilities.multi_membership {
            Self::Labels
        } else {
            Self::Folders
        }
    }
}

/// The state after `change` and the deltas that get there from `before`.
///
/// # Errors
/// `OrganizeUnavailable` when the account lacks a mailbox the change needs, or a
/// restore names several mailboxes on a folder provider.
pub(crate) fn plan(
    change: &Change,
    before: &Organizable,
    roles: &RoleMailboxes,
    model: MembershipModel,
) -> Result<(Organizable, Vec<Delta>), Error> {
    let after = match change {
        Change::Undo(_) => return Err(Error::OperationUnavailable),
        Change::SetUnread(unread) => Organizable {
            membership: before.membership.clone(),
            unread: *unread,
        },
        Change::Move(folder) => Organizable {
            membership: membership_after_move(*folder, &before.membership, roles, model)?,
            unread: before.unread,
        },
        Change::RestoreMailboxes(mailboxes) => {
            if model == MembershipModel::Folders && mailboxes.len() != 1 {
                return Err(Error::OrganizeUnavailable);
            }
            Organizable {
                membership: mailboxes.iter().copied().collect(),
                unread: before.unread,
            }
        }
        Change::SetStarred(starred) => {
            let mailbox = roles.starred.ok_or(Error::OrganizeUnavailable)?;
            let mut after = labelled(before, model, mailbox, *starred)?;
            if !starred {
                after
                    .membership
                    .retain(|id| !roles.colored_stars.contains(id));
            }
            after
        }
        Change::MoveToMailbox(mailbox) => {
            if !roles.is_label(*mailbox) {
                return Err(Error::OrganizeUnavailable);
            }
            Organizable {
                membership: membership_after_move_to(*mailbox, &before.membership, roles, model),
                unread: before.unread,
            }
        }
        Change::AddLabel(mailbox) | Change::RemoveLabel(mailbox) => {
            if !roles.is_label(*mailbox) {
                return Err(Error::OrganizeUnavailable);
            }
            labelled(
                before,
                model,
                *mailbox,
                matches!(change, Change::AddLabel(_)),
            )?
        }
    };
    let deltas = deltas_between(before, &after);
    Ok((after, deltas))
}

/// `before` with `mailbox` added or removed, on providers with labels.
fn labelled(
    before: &Organizable,
    model: MembershipModel,
    mailbox: MailboxId,
    present: bool,
) -> Result<Organizable, Error> {
    if model == MembershipModel::Folders {
        return Err(Error::OrganizeUnavailable);
    }
    let mut membership = before.membership.clone();
    if present {
        membership.insert(mailbox);
    } else {
        membership.remove(&mailbox);
    }
    Ok(Organizable {
        membership,
        unread: before.unread,
    })
}

/// Where a message is after moving it into `target`, one of the account's own
/// mailboxes.
fn membership_after_move_to(
    target: MailboxId,
    current: &BTreeSet<MailboxId>,
    roles: &RoleMailboxes,
    model: MembershipModel,
) -> BTreeSet<MailboxId> {
    if model == MembershipModel::Folders {
        return BTreeSet::from([target]);
    }
    let mut next = current.clone();
    for role in [roles.inbox, roles.spam, roles.trash].into_iter().flatten() {
        next.remove(&role);
    }
    next.insert(target);
    next
}

fn membership_after_move(
    folder: Folder,
    current: &BTreeSet<MailboxId>,
    roles: &RoleMailboxes,
    model: MembershipModel,
) -> Result<BTreeSet<MailboxId>, Error> {
    if model == MembershipModel::Folders {
        let target = roles
            .mailbox_for(folder)
            .ok_or(Error::OrganizeUnavailable)?;
        return Ok(BTreeSet::from([target]));
    }

    // Labels: Inbox, Trash and Spam are labels; other labels stay where they are. A
    // folder holds the message alone, so entering one leaves the others. Spam is
    // optional for every move except into it: an account without one can still
    // archive, trash and restore.
    let inbox = roles.inbox.ok_or(Error::OrganizeUnavailable)?;
    let trash = roles.trash.ok_or(Error::OrganizeUnavailable)?;
    let mut next = current.clone();
    let mut leave_spam = || {
        if let Some(spam) = roles.spam {
            next.remove(&spam);
        }
    };
    match folder {
        Folder::Inbox => {
            leave_spam();
            next.remove(&trash);
            next.insert(inbox);
        }
        Folder::Archive => {
            leave_spam();
            next.remove(&inbox);
            next.remove(&trash);
        }
        Folder::Trash => {
            leave_spam();
            next.remove(&inbox);
            next.insert(trash);
        }
        Folder::Spam => {
            let spam = roles.spam.ok_or(Error::OrganizeUnavailable)?;
            next.remove(&inbox);
            next.remove(&trash);
            next.insert(spam);
        }
    }
    Ok(next)
}

pub(crate) fn deltas_between(before: &Organizable, after: &Organizable) -> Vec<Delta> {
    let mut deltas: Vec<Delta> = before
        .membership
        .difference(&after.membership)
        .map(|&mailbox| Delta::RemoveMailbox(mailbox))
        .collect();
    deltas.extend(
        after
            .membership
            .difference(&before.membership)
            .map(|&mailbox| Delta::AddMailbox(mailbox)),
    );
    if before.unread != after.unread {
        deltas.push(Delta::SetUnread(after.unread));
    }
    deltas
}

impl Delta {
    pub(crate) fn apply(self, state: &mut Organizable, model: MembershipModel) {
        match self {
            Self::AddMailbox(mailbox) => {
                if model == MembershipModel::Folders {
                    state.membership.clear();
                }
                state.membership.insert(mailbox);
            }
            Self::RemoveMailbox(mailbox) => {
                state.membership.remove(&mailbox);
            }
            Self::SetUnread(unread) => state.unread = unread,
        }
    }

    pub(crate) fn inverse(self) -> Self {
        match self {
            Self::AddMailbox(mailbox) => Self::RemoveMailbox(mailbox),
            Self::RemoveMailbox(mailbox) => Self::AddMailbox(mailbox),
            Self::SetUnread(unread) => Self::SetUnread(!unread),
        }
    }

    pub(crate) fn field(self) -> Option<MailboxId> {
        match self {
            Self::AddMailbox(mailbox) | Self::RemoveMailbox(mailbox) => Some(mailbox),
            Self::SetUnread(_) => None,
        }
    }
}

impl Engine {
    /// Applies `command` to the target account's local state and queues it for
    /// synchronization, both in one transaction.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `OrganizeUnavailable`, `MessageNotFound`,
    /// `MailboxNotFound`, or `SourceUnavailable`.
    pub async fn execute(&self, command: Command) -> Result<Outcome, Error> {
        let MessageTarget {
            account_id,
            message_id,
        } = command.target;
        let open = self.find_account(account_id)?;
        let capabilities = open.account.capabilities;
        if !capabilities.organize {
            return Err(Error::OrganizeUnavailable);
        }
        let model = MembershipModel::from_capabilities(capabilities);
        let store = open.store_or_unavailable()?;

        if let Change::Undo(operation_id) = command.change {
            store
                .undo_operation(message_id, operation_id, model)
                .await?;
            self.wake_outbox(account_id).await;
            return Ok(Outcome::Undone);
        }
        let Some(operation_id) = store.record(message_id, &command.change, model).await? else {
            return Ok(Outcome::Unchanged);
        };
        self.wake_outbox(account_id).await;
        Ok(Outcome::Recorded {
            operation_id,
            undo: Command {
                target: command.target,
                change: Change::Undo(operation_id),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INBOX: MailboxId = MailboxId(1);
    const ARCHIVE: MailboxId = MailboxId(2);
    const TRASH: MailboxId = MailboxId(3);
    const PROJECTS: MailboxId = MailboxId(4);
    const STARRED: MailboxId = MailboxId(5);
    const SENT: MailboxId = MailboxId(6);
    const SPAM: MailboxId = MailboxId(7);

    const LABEL_ROLES: RoleMailboxes = RoleMailboxes {
        inbox: Some(INBOX),
        archive: None,
        trash: Some(TRASH),
        spam: Some(SPAM),
        starred: Some(STARRED),
        colored_stars: BTreeSet::new(),
        other_roles: BTreeSet::new(),
    };
    const FOLDER_ROLES: RoleMailboxes = RoleMailboxes {
        inbox: Some(INBOX),
        archive: Some(ARCHIVE),
        trash: Some(TRASH),
        spam: Some(SPAM),
        starred: None,
        colored_stars: BTreeSet::new(),
        other_roles: BTreeSet::new(),
    };

    fn message_in(mailboxes: &[MailboxId]) -> Organizable {
        Organizable {
            membership: mailboxes.iter().copied().collect(),
            unread: true,
        }
    }

    fn mailboxes_after(
        change: &Change,
        before: &Organizable,
        roles: &RoleMailboxes,
        model: MembershipModel,
    ) -> Result<Vec<MailboxId>, Error> {
        let (after, _) = plan(change, before, roles, model)?;
        Ok(after.membership.into_iter().collect())
    }

    #[test]
    fn archiving_a_labelled_message_removes_only_the_inbox_label() -> Result<(), Error> {
        let before = message_in(&[INBOX, PROJECTS]);
        let (after, deltas) = plan(
            &Change::Move(Folder::Archive),
            &before,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(after.membership, BTreeSet::from([PROJECTS]));
        assert_eq!(deltas, [Delta::RemoveMailbox(INBOX)]);
        assert_eq!(LABEL_ROLES.folder_of(&after.membership), Folder::Archive);
        Ok(())
    }

    #[test]
    fn trashing_and_restoring_labels_keep_custom_labels() -> Result<(), Error> {
        let before = message_in(&[INBOX, PROJECTS]);
        let model = MembershipModel::Labels;
        let trashed = mailboxes_after(&Change::Move(Folder::Trash), &before, &LABEL_ROLES, model)?;
        assert_eq!(trashed, [TRASH, PROJECTS]);

        let in_trash = message_in(&trashed);
        let restored =
            mailboxes_after(&Change::Move(Folder::Inbox), &in_trash, &LABEL_ROLES, model)?;
        assert_eq!(restored, [INBOX, PROJECTS]);
        Ok(())
    }

    #[test]
    fn moving_on_a_folder_provider_replaces_the_folder() -> Result<(), Error> {
        let before = message_in(&[PROJECTS]);
        let (after, deltas) = plan(
            &Change::Move(Folder::Trash),
            &before,
            &FOLDER_ROLES,
            MembershipModel::Folders,
        )?;
        assert_eq!(after.membership, BTreeSet::from([TRASH]));
        assert_eq!(
            deltas,
            [Delta::RemoveMailbox(PROJECTS), Delta::AddMailbox(TRASH)]
        );
        Ok(())
    }

    #[test]
    fn undoing_a_move_restores_the_exact_previous_mailboxes() -> Result<(), Error> {
        // Archiving from a custom folder must not undo into the Archive folder.
        let before = message_in(&[PROJECTS]);
        let change = Change::Move(Folder::Archive);
        let undo = Change::RestoreMailboxes(before.membership.iter().copied().collect());
        assert_eq!(undo, Change::RestoreMailboxes(vec![PROJECTS]));

        let (archived, _) = plan(&change, &before, &FOLDER_ROLES, MembershipModel::Folders)?;
        let restored = mailboxes_after(&undo, &archived, &FOLDER_ROLES, MembershipModel::Folders)?;
        assert_eq!(restored, [PROJECTS]);
        Ok(())
    }

    #[test]
    fn a_missing_role_mailbox_makes_the_move_unavailable() {
        let no_archive = RoleMailboxes {
            archive: None,
            ..FOLDER_ROLES
        };
        let result = plan(
            &Change::Move(Folder::Archive),
            &message_in(&[INBOX]),
            &no_archive,
            MembershipModel::Folders,
        );
        assert_eq!(result, Err(Error::OrganizeUnavailable));
    }

    #[test]
    fn a_folder_provider_cannot_restore_several_mailboxes() {
        let result = plan(
            &Change::RestoreMailboxes(vec![INBOX, PROJECTS]),
            &message_in(&[ARCHIVE]),
            &FOLDER_ROLES,
            MembershipModel::Folders,
        );
        assert_eq!(result, Err(Error::OrganizeUnavailable));
    }

    #[test]
    fn read_state_changes_only_the_read_state() -> Result<(), Error> {
        let before = message_in(&[INBOX]);
        let (after, deltas) = plan(
            &Change::SetUnread(false),
            &before,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(after.membership, before.membership);
        assert_eq!(deltas, [Delta::SetUnread(false)]);
        assert_eq!(deltas[0].inverse(), Delta::SetUnread(true));
        Ok(())
    }

    #[test]
    fn starring_adds_the_starred_mailbox_and_keeps_everything_else() -> Result<(), Error> {
        let before = message_in(&[INBOX, PROJECTS]);
        let (after, deltas) = plan(
            &Change::SetStarred(true),
            &before,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(after.membership, BTreeSet::from([INBOX, PROJECTS, STARRED]));
        assert_eq!(deltas, [Delta::AddMailbox(STARRED)]);
        assert!(LABEL_ROLES.is_starred(&after.membership));

        let (unstarred, _) = plan(
            &Change::SetStarred(false),
            &after,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(unstarred.membership, before.membership);
        Ok(())
    }

    #[test]
    fn archiving_keeps_a_star() -> Result<(), Error> {
        let before = message_in(&[INBOX, STARRED]);
        let (after, _) = plan(
            &Change::Move(Folder::Archive),
            &before,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(after.membership, BTreeSet::from([STARRED]));
        Ok(())
    }

    #[test]
    fn labels_apply_and_remove_only_on_folder_providers() -> Result<(), Error> {
        let before = message_in(&[INBOX]);
        let (labelled, deltas) = plan(
            &Change::AddLabel(PROJECTS),
            &before,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(deltas, [Delta::AddMailbox(PROJECTS)]);
        let (unlabelled, _) = plan(
            &Change::RemoveLabel(PROJECTS),
            &labelled,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(unlabelled.membership, before.membership);

        let on_folders = plan(
            &Change::AddLabel(PROJECTS),
            &before,
            &FOLDER_ROLES,
            MembershipModel::Folders,
        );
        assert_eq!(on_folders, Err(Error::OrganizeUnavailable));
        Ok(())
    }

    #[test]
    fn moving_to_a_label_leaves_the_inbox_and_keeps_other_labels() -> Result<(), Error> {
        let before = message_in(&[INBOX, STARRED, SPAM]);
        let (after, deltas) = plan(
            &Change::MoveToMailbox(PROJECTS),
            &before,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(after.membership, BTreeSet::from([STARRED, PROJECTS]));
        assert!(deltas.contains(&Delta::AddMailbox(PROJECTS)));
        assert!(deltas.contains(&Delta::RemoveMailbox(INBOX)));
        Ok(())
    }

    #[test]
    fn moving_to_a_folder_replaces_the_folder_and_only_own_mailboxes_qualify() {
        let moved = mailboxes_after(
            &Change::MoveToMailbox(PROJECTS),
            &message_in(&[INBOX]),
            &FOLDER_ROLES,
            MembershipModel::Folders,
        );
        assert_eq!(moved, Ok(vec![PROJECTS]));
        for role_mailbox in [INBOX, TRASH, SPAM, ARCHIVE] {
            let result = plan(
                &Change::MoveToMailbox(role_mailbox),
                &message_in(&[PROJECTS]),
                &FOLDER_ROLES,
                MembershipModel::Folders,
            );
            assert_eq!(result, Err(Error::OrganizeUnavailable), "{role_mailbox:?}");
        }
    }

    #[test]
    fn role_mailboxes_are_not_labels() {
        let mut roles = LABEL_ROLES;
        roles.other_roles.insert(SENT);
        for role_mailbox in [INBOX, TRASH, SPAM, STARRED, SENT] {
            let result = plan(
                &Change::AddLabel(role_mailbox),
                &message_in(&[INBOX]),
                &roles,
                MembershipModel::Labels,
            );
            assert_eq!(result, Err(Error::OrganizeUnavailable), "{role_mailbox:?}");
        }
    }

    #[test]
    fn starring_without_a_starred_mailbox_or_on_folders_is_unavailable() {
        let no_star = RoleMailboxes {
            starred: None,
            ..LABEL_ROLES
        };
        for (roles, model) in [
            (&no_star, MembershipModel::Labels),
            (&FOLDER_ROLES, MembershipModel::Folders),
        ] {
            let result = plan(
                &Change::SetStarred(true),
                &message_in(&[INBOX]),
                roles,
                model,
            );
            assert_eq!(result, Err(Error::OrganizeUnavailable));
        }
    }

    #[test]
    fn spam_replaces_the_inbox_and_keeps_labels_and_stars() -> Result<(), Error> {
        let before = message_in(&[INBOX, PROJECTS, STARRED]);
        let (after, deltas) = plan(
            &Change::Move(Folder::Spam),
            &before,
            &LABEL_ROLES,
            MembershipModel::Labels,
        )?;
        assert_eq!(after.membership, BTreeSet::from([SPAM, PROJECTS, STARRED]));
        assert_eq!(
            deltas,
            [Delta::RemoveMailbox(INBOX), Delta::AddMailbox(SPAM)]
        );
        assert_eq!(LABEL_ROLES.folder_of(&after.membership), Folder::Spam);
        Ok(())
    }

    #[test]
    fn not_spam_returns_to_the_inbox_and_leaves_spam() -> Result<(), Error> {
        let in_spam = message_in(&[SPAM, PROJECTS]);
        let model = MembershipModel::Labels;
        let restored =
            mailboxes_after(&Change::Move(Folder::Inbox), &in_spam, &LABEL_ROLES, model)?;
        assert_eq!(restored, [INBOX, PROJECTS]);
        Ok(())
    }

    #[test]
    fn trashing_or_archiving_spam_leaves_the_spam_label() -> Result<(), Error> {
        let in_spam = message_in(&[SPAM]);
        let model = MembershipModel::Labels;
        let trashed = mailboxes_after(&Change::Move(Folder::Trash), &in_spam, &LABEL_ROLES, model)?;
        assert_eq!(trashed, [TRASH]);
        let archived = mailboxes_after(
            &Change::Move(Folder::Archive),
            &in_spam,
            &LABEL_ROLES,
            model,
        )?;
        assert!(archived.is_empty());
        Ok(())
    }

    #[test]
    fn trash_wins_over_spam_when_both_are_present() {
        let both = BTreeSet::from([SPAM, TRASH]);
        assert_eq!(LABEL_ROLES.folder_of(&both), Folder::Trash);
    }

    #[test]
    fn folder_providers_move_to_the_spam_folder_and_back() -> Result<(), Error> {
        let model = MembershipModel::Folders;
        let spammed = mailboxes_after(
            &Change::Move(Folder::Spam),
            &message_in(&[INBOX]),
            &FOLDER_ROLES,
            model,
        )?;
        assert_eq!(spammed, [SPAM]);
        let restored = mailboxes_after(
            &Change::Move(Folder::Inbox),
            &message_in(&spammed),
            &FOLDER_ROLES,
            model,
        )?;
        assert_eq!(restored, [INBOX]);
        Ok(())
    }

    #[test]
    fn an_account_without_a_spam_mailbox_can_still_move_but_not_to_spam() -> Result<(), Error> {
        let no_spam = RoleMailboxes {
            spam: None,
            ..LABEL_ROLES
        };
        let model = MembershipModel::Labels;
        let archived = mailboxes_after(
            &Change::Move(Folder::Archive),
            &message_in(&[INBOX]),
            &no_spam,
            model,
        )?;
        assert!(archived.is_empty());
        let result = plan(
            &Change::Move(Folder::Spam),
            &message_in(&[INBOX]),
            &no_spam,
            model,
        );
        assert_eq!(result, Err(Error::OrganizeUnavailable));
        Ok(())
    }
}
