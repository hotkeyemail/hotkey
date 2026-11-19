//! A message's source vanished: the copy a change would act on is gone, because
//! another client deleted or moved it. Local drafts are never deleted by remote
//! changes, and an unsent change to a deleted message ends as `obsolete` rather
//! than failing or resurrecting it.
use crate::provider::{ApplyResult, ProviderError};

/// What to do with a message after the provider stopped listing one of its copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyDisposition {
    /// Other copies remain: forget only this one.
    ForgetCopy,
    /// It was the last copy but the person's operations refer to the message:
    /// keep the message and their receipts, mark pending work `obsolete` and hide
    /// the message from every mailbox.
    ObsoleteMessage,
    /// It was the last copy and nothing refers to the message: delete it.
    DeleteMessage,
}

/// Decides what a copy that vanished from the provider means for its message.
/// `copies` counts the message's copies including the vanished one.
pub(crate) fn last_copy_vanished(copies: u32, has_operation_history: bool) -> CopyDisposition {
    if copies > 1 {
        CopyDisposition::ForgetCopy
    } else if has_operation_history {
        CopyDisposition::ObsoleteMessage
    } else {
        CopyDisposition::DeleteMessage
    }
}

/// How the provider's answer to an organizing push settles its operations. A
/// message deleted remotely makes the operations `obsolete`; a refusal fails them
/// so the person can retry or discard; other errors are not a verdict on the
/// operations and are returned for the worker to handle (retry, reconnect).
///
/// # Errors
/// The provider error to handle, when it says nothing about the operations.
pub(crate) fn apply_error_outcome(error: ProviderError) -> Result<ApplyResult, ProviderError> {
    match error {
        ProviderError::MessageMissing => Ok(ApplyResult::Obsolete),
        ProviderError::Failed => Ok(ApplyResult::Rejected),
        other => Err(other),
    }
}

/// What an adapter found when a move's source location was gone, searching by
/// `Message-ID`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLookup {
    /// The message is already in the destination.
    AtDestination,
    /// The message is gone from the provider.
    Gone,
}

/// Settles a move whose source location vanished (folder providers, where a move
/// is copy and delete): already at the destination is a success, gone is
/// `obsolete`.
#[must_use]
pub fn resolve_moved_source(lookup: SourceLookup) -> ApplyResult {
    match lookup {
        SourceLookup::AtDestination => ApplyResult::Applied,
        SourceLookup::Gone => ApplyResult::Obsolete,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vanished_copy_is_judged_by_what_remains_and_what_refers_to_the_message() {
        let cases = [
            (
                "another copy remains",
                2,
                false,
                CopyDisposition::ForgetCopy,
            ),
            (
                "another copy remains, with history",
                3,
                true,
                CopyDisposition::ForgetCopy,
            ),
            (
                "last copy, no history",
                1,
                false,
                CopyDisposition::DeleteMessage,
            ),
            (
                "last copy, with history",
                1,
                true,
                CopyDisposition::ObsoleteMessage,
            ),
        ];
        for (name, copies, history, expected) in cases {
            assert_eq!(last_copy_vanished(copies, history), expected, "{name}");
        }
    }

    #[test]
    fn provider_errors_become_verdicts_only_when_they_are_one() {
        let cases = [
            (ProviderError::MessageMissing, Ok(ApplyResult::Obsolete)),
            (ProviderError::Failed, Ok(ApplyResult::Rejected)),
            (ProviderError::Temporary, Err(ProviderError::Temporary)),
            (
                ProviderError::AuthorizationRejected,
                Err(ProviderError::AuthorizationRejected),
            ),
            (
                ProviderError::CursorExpired,
                Err(ProviderError::CursorExpired),
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(apply_error_outcome(error), expected, "{error}");
        }
    }

    #[test]
    fn a_move_whose_source_vanished_is_settled_by_where_the_message_is() {
        assert_eq!(
            resolve_moved_source(SourceLookup::AtDestination),
            ApplyResult::Applied
        );
        assert_eq!(
            resolve_moved_source(SourceLookup::Gone),
            ApplyResult::Obsolete
        );
    }
}
