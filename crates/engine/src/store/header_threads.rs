//! RFC identifiers connect providerless threads, including missing ancestors.
use super::{StoreError, WriteTransaction};

/// Joins all known identifiers into the oldest local thread. All changes share the
/// message write transaction, so an interruption cannot leave half a merge.
pub(super) async fn resolve(
    tx: &mut WriteTransaction<'_>,
    current: i64,
    identifier: Option<&str>,
    references: &[String],
) -> Result<i64, StoreError> {
    let mut threads = std::collections::BTreeSet::from([current]);
    let identifiers: std::collections::BTreeSet<&str> = identifier
        .into_iter()
        .chain(references.iter().map(String::as_str))
        .filter(|id| !id.is_empty())
        .collect();
    for &identifier in &identifiers {
        if let Some(thread) = sqlx::query_scalar!(
            "SELECT thread_id FROM header_threads WHERE identifier = ?",
            identifier
        )
        .fetch_optional(&mut **tx)
        .await?
        {
            threads.insert(thread);
        }
    }
    let winner = threads.first().copied().unwrap_or(current);
    for &loser in threads.iter().filter(|&&thread| thread != winner) {
        sqlx::query!(
            "UPDATE messages SET thread_id = ? WHERE thread_id = ?",
            winner,
            loser
        )
        .execute(&mut **tx)
        .await?;
        sqlx::query!(
            "UPDATE header_threads SET thread_id = ? WHERE thread_id = ?",
            winner,
            loser
        )
        .execute(&mut **tx)
        .await?;
        // Keep empty thread identities valid for any concurrent reader's old selection.
    }
    for identifier in identifiers {
        sqlx::query!(
            "INSERT INTO header_threads (identifier, thread_id) VALUES (?, ?)
             ON CONFLICT(identifier) DO UPDATE SET thread_id = excluded.thread_id",
            identifier,
            winner
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(winner)
}
