//! Flag and membership deltas: the person's edits are recorded as "add Inbox",
//! "remove Inbox", "set read" rather than as full state, so they merge with what
//! the provider changed meanwhile. The last writer wins per field.
use crate::organize::{Delta, MembershipModel, Organizable, deltas_between};

/// What the person sees: the confirmed `base` with every pending delta replayed in
/// the order it was made.
///
/// A folder provider has one destination field, so only the latest destination
/// counts and the removal of the old folder is ignored, even if the provider moved
/// the message meanwhile.
pub(crate) fn project_pending(
    mut base: Organizable,
    pending: &[Delta],
    model: MembershipModel,
) -> Organizable {
    for delta in pending {
        if model == MembershipModel::Folders && matches!(delta, Delta::RemoveMailbox(_)) {
            continue;
        }
        delta.apply(&mut base, model);
    }
    base
}

/// The single change that takes `base` to where `operations` (oldest first, each a
/// list of deltas) leave it. Several operations on one target push as one request.
pub(crate) fn batch_deltas(
    base: &Organizable,
    operations: &[Vec<Delta>],
    model: MembershipModel,
) -> Vec<Delta> {
    let mut desired = base.clone();
    for delta in operations.iter().flatten() {
        delta.apply(&mut desired, model);
    }
    deltas_between(base, &desired)
}

/// The deltas that undo an operation, without overriding what the person decided
/// afterwards. `later` holds the deltas of newer operations on the same target. A
/// field a newer operation set stays as it is; on a folder provider any newer move
/// keeps the destination.
pub(crate) fn compensation(own: &[Delta], later: &[Delta], model: MembershipModel) -> Vec<Delta> {
    let later_fields: Vec<_> = later.iter().map(|delta| delta.field()).collect();
    let later_move = model == MembershipModel::Folders && later_fields.iter().any(Option::is_some);
    own.iter()
        .filter(|delta| {
            let field = delta.field();
            !later_fields.contains(&field) && !(later_move && field.is_some())
        })
        .map(|delta| delta.inverse())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::MailboxId;
    use crate::organize::MembershipModel::{Folders, Labels};

    const INBOX: MailboxId = MailboxId(1);
    const ARCHIVE: MailboxId = MailboxId(2);
    const TRASH: MailboxId = MailboxId(3);
    const LABEL: MailboxId = MailboxId(4);

    fn state(mailboxes: &[MailboxId], unread: bool) -> Organizable {
        Organizable {
            membership: mailboxes.iter().copied().collect::<BTreeSet<_>>(),
            unread,
        }
    }

    #[test]
    fn pending_deltas_merge_over_the_confirmed_state() {
        use Delta::{AddMailbox as Add, RemoveMailbox as Remove, SetUnread as Unread};
        struct Case {
            name: &'static str,
            model: MembershipModel,
            base: Organizable,
            pending: Vec<Delta>,
            expected: Organizable,
        }
        let cases = [
            Case {
                name: "no pending change shows the confirmed state",
                model: Labels,
                base: state(&[INBOX], true),
                pending: vec![],
                expected: state(&[INBOX], true),
            },
            Case {
                name: "the provider's change survives an unrelated edit",
                model: Labels,
                base: state(&[INBOX, LABEL], true),
                pending: vec![Unread(false)],
                expected: state(&[INBOX, LABEL], false),
            },
            Case {
                name: "the last writer wins per mailbox",
                model: Labels,
                base: state(&[INBOX], false),
                pending: vec![Remove(INBOX), Add(INBOX), Remove(INBOX)],
                expected: state(&[], false),
            },
            Case {
                name: "the last writer wins for the read flag",
                model: Labels,
                base: state(&[INBOX], true),
                pending: vec![Unread(false), Unread(true), Unread(false)],
                expected: state(&[INBOX], false),
            },
            Case {
                name: "a label edit leaves other labels alone",
                model: Labels,
                base: state(&[INBOX, LABEL], false),
                pending: vec![Add(TRASH), Remove(INBOX)],
                expected: state(&[LABEL, TRASH], false),
            },
            Case {
                name: "folders keep the latest destination",
                model: Folders,
                base: state(&[INBOX], false),
                pending: vec![Remove(INBOX), Add(ARCHIVE), Remove(ARCHIVE), Add(TRASH)],
                expected: state(&[TRASH], false),
            },
            Case {
                name: "folders ignore the removal of a folder the provider already left",
                model: Folders,
                base: state(&[ARCHIVE], true),
                pending: vec![Remove(INBOX), Add(TRASH)],
                expected: state(&[TRASH], true),
            },
            Case {
                name: "folders apply a read flag beside a move",
                model: Folders,
                base: state(&[INBOX], true),
                pending: vec![Unread(false), Add(ARCHIVE)],
                expected: state(&[ARCHIVE], false),
            },
        ];
        for case in cases {
            assert_eq!(
                project_pending(case.base, &case.pending, case.model),
                case.expected,
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn operations_on_one_target_batch_into_one_change() {
        use Delta::{AddMailbox as Add, RemoveMailbox as Remove, SetUnread as Unread};
        type Case = (
            &'static str,
            MembershipModel,
            Organizable,
            Vec<Vec<Delta>>,
            Vec<Delta>,
        );
        let cases: [Case; 4] = [
            (
                "nothing queued",
                Labels,
                state(&[INBOX], true),
                vec![],
                vec![],
            ),
            (
                "an edit and its reversal cancel out",
                Labels,
                state(&[INBOX], true),
                vec![vec![Remove(INBOX)], vec![Add(INBOX)]],
                vec![],
            ),
            (
                "membership removals come before additions, then the flag",
                Labels,
                state(&[INBOX], true),
                vec![vec![Remove(INBOX), Add(ARCHIVE)], vec![Unread(false)]],
                vec![Remove(INBOX), Add(ARCHIVE), Unread(false)],
            ),
            (
                "folders collapse successive moves into the final one",
                Folders,
                state(&[INBOX], false),
                vec![vec![Add(ARCHIVE)], vec![Add(TRASH)]],
                vec![Remove(INBOX), Add(TRASH)],
            ),
        ];
        for (name, model, base, operations, expected) in cases {
            assert_eq!(batch_deltas(&base, &operations, model), expected, "{name}");
        }
    }

    #[test]
    fn undo_never_overrides_a_newer_decision() {
        use Delta::{AddMailbox as Add, RemoveMailbox as Remove, SetUnread as Unread};
        type Case = (
            &'static str,
            MembershipModel,
            Vec<Delta>,
            Vec<Delta>,
            Vec<Delta>,
        );
        let cases: [Case; 6] = [
            (
                "nothing newer: invert everything",
                Labels,
                vec![Remove(INBOX), Unread(false)],
                vec![],
                vec![Add(INBOX), Unread(true)],
            ),
            (
                "a newer change to the same mailbox is kept",
                Labels,
                vec![Remove(INBOX), Add(LABEL)],
                vec![Add(INBOX)],
                vec![Remove(LABEL)],
            ),
            (
                "a newer read flag is kept",
                Labels,
                vec![Unread(false), Add(LABEL)],
                vec![Unread(true)],
                vec![Remove(LABEL)],
            ),
            (
                "a newer change to another field does not matter",
                Labels,
                vec![Unread(false)],
                vec![Add(LABEL)],
                vec![Unread(true)],
            ),
            (
                "folders: any newer move keeps the destination",
                Folders,
                vec![Remove(INBOX), Add(ARCHIVE), Unread(false)],
                vec![Add(TRASH)],
                vec![Unread(true)],
            ),
            (
                "folders: a newer read flag leaves the move to undo",
                Folders,
                vec![Remove(INBOX), Add(ARCHIVE)],
                vec![Unread(false)],
                vec![Add(INBOX), Remove(ARCHIVE)],
            ),
        ];
        for (name, model, own, later, expected) in cases {
            assert_eq!(compensation(&own, &later, model), expected, "{name}");
        }
    }
}
