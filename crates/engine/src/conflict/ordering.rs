//! Ordering: operations on the same target push strictly in order, so a later change
//! never overtakes an earlier one that is waiting, failed or of unknown outcome.
//! Different targets are independent; one target's failure never blocks another.
use crate::OperationState;

/// A queued, failed or uncertain operation, as storage lists them (oldest first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub operation: i64,
    pub target: i64,
    pub state: OperationState,
    /// A push of this operation may have reached the provider already.
    pub attempted: bool,
    /// The target still has a provider copy that can be changed.
    pub reachable: bool,
}

/// The operations to push together next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selection {
    pub target: i64,
    pub attempted: bool,
    pub operations: Vec<i64>,
}

/// Chooses the next batch from `candidates`, which must be in operation order.
///
/// Work already attempted goes first, because replaying it settles whether it
/// reached the provider. Within a target, only the oldest unresolved operation is
/// eligible to start a batch; operations behind a failed or uncertain one wait for
/// it to be retried or discarded. A batch holds at most `limit` operations that
/// share the first one's attempted flag.
pub(crate) fn select_batch(candidates: &[Candidate], limit: usize) -> Option<Selection> {
    let blocks = |state| matches!(state, OperationState::Failed | OperationState::Uncertain);
    let first = candidates
        .iter()
        .enumerate()
        .filter(|(index, candidate)| {
            candidate.state == OperationState::Queued
                && candidate.reachable
                && !candidates[..*index]
                    .iter()
                    .any(|prior| prior.target == candidate.target)
        })
        .map(|(_, candidate)| candidate)
        .min_by_key(|candidate| (!candidate.attempted, candidate.operation))?;
    let mut operations = Vec::new();
    let mut blocked = false;
    for candidate in candidates.iter().filter(|c| c.target == first.target) {
        blocked |= blocks(candidate.state);
        if !blocked
            && candidate.state == OperationState::Queued
            && candidate.attempted == first.attempted
        {
            operations.push(candidate.operation);
            if operations.len() == limit {
                break;
            }
        }
    }
    Some(Selection {
        target: first.target,
        attempted: first.attempted,
        operations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use OperationState::{Failed, Queued, Uncertain};

    fn op(operation: i64, target: i64, state: OperationState) -> Candidate {
        Candidate {
            operation,
            target,
            state,
            attempted: false,
            reachable: true,
        }
    }

    fn attempted(mut candidate: Candidate) -> Candidate {
        candidate.attempted = true;
        candidate
    }

    fn unreachable(mut candidate: Candidate) -> Candidate {
        candidate.reachable = false;
        candidate
    }

    fn chosen(candidates: &[Candidate], limit: usize) -> Option<(i64, Vec<i64>)> {
        select_batch(candidates, limit).map(|s| (s.target, s.operations))
    }

    #[test]
    fn the_next_batch_respects_per_target_order() {
        type Case = (&'static str, Vec<Candidate>, usize, Option<(i64, Vec<i64>)>);
        let cases: [Case; 9] = [
            ("nothing queued", vec![], 8, None),
            (
                "the oldest operation goes first",
                vec![op(1, 10, Queued), op(2, 11, Queued)],
                8,
                Some((10, vec![1])),
            ),
            (
                "operations on one target batch in order",
                vec![op(1, 10, Queued), op(2, 10, Queued), op(3, 11, Queued)],
                8,
                Some((10, vec![1, 2])),
            ),
            (
                "the batch is bounded",
                vec![op(1, 10, Queued), op(2, 10, Queued), op(3, 10, Queued)],
                2,
                Some((10, vec![1, 2])),
            ),
            (
                "a failed operation blocks its target but not others",
                vec![op(1, 10, Failed), op(2, 10, Queued), op(3, 11, Queued)],
                8,
                Some((11, vec![3])),
            ),
            (
                "an uncertain operation blocks its target",
                vec![op(1, 10, Uncertain), op(2, 10, Queued)],
                8,
                None,
            ),
            (
                "attempted work is replayed before new work",
                vec![op(1, 10, Queued), attempted(op(2, 11, Queued))],
                8,
                Some((11, vec![2])),
            ),
            (
                "attempted and new operations do not share a batch",
                vec![attempted(op(1, 10, Queued)), op(2, 10, Queued)],
                8,
                Some((10, vec![1])),
            ),
            (
                "a target without a provider copy is skipped",
                vec![unreachable(op(1, 10, Queued)), op(2, 11, Queued)],
                8,
                Some((11, vec![2])),
            ),
        ];
        for (name, candidates, limit, expected) in cases {
            assert_eq!(chosen(&candidates, limit), expected, "{name}");
        }
    }

    #[test]
    fn a_failure_later_in_the_line_ends_the_batch_there() {
        let candidates = [op(1, 10, Queued), op(2, 10, Failed), op(3, 10, Queued)];
        assert_eq!(chosen(&candidates, 8), Some((10, vec![1])));
    }
}
