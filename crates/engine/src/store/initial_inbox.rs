//! The bounded first Inbox header scan, independent of older history.
use super::{AccountStore, StoreError, open_writer};
impl AccountStore {
    pub(crate) async fn initial_inbox(
        &self,
        scope: &str,
    ) -> Result<(u32, Option<String>, bool), StoreError> {
        let row: Option<(i64, Option<String>, bool)> =
            sqlx::query_as("SELECT listed, page, complete FROM initial_inbox WHERE scope = ?")
                .bind(scope)
                .fetch_optional(&self.readers)
                .await?;
        match row {
            Some((listed, page, complete)) => Ok((
                u32::try_from(listed).map_err(|_| StoreError::Corrupt)?,
                page,
                complete,
            )),
            None => Ok((0, None, false)),
        }
    }
    pub(crate) async fn save_initial_inbox(
        &self,
        scope: &str,
        listed: u32,
        page: Option<&str>,
        complete: bool,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        sqlx::query("INSERT INTO initial_inbox (scope, listed, page, complete) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (scope) DO UPDATE SET listed = ?2, page = ?3, complete = ?4")
            .bind(scope).bind(i64::from(listed)).bind(page).bind(complete).execute(open_writer(&mut guard)?).await?;
        self.notify_change();
        Ok(())
    }
}
