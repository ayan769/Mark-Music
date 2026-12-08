//! Account-scoped library data stored on this device.
pub(crate) mod actor;
pub(crate) mod causal;
pub(crate) mod chapters;
pub(crate) mod favorite_order;
pub(crate) mod history_delete;
mod identity;
pub(crate) mod local_data;
pub(crate) mod playlist_order;
mod register_writer;
pub(crate) mod source_titles;
pub(crate) mod statistics;
pub(crate) mod visibility;

pub(crate) fn init(c: &rusqlite::Connection) -> rusqlite::Result<()> {
    crate::infrastructure::repositories::list_preferences::init(c)?;
    // Existing profiles store local sort, source metadata and register writers in this table.
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS sync_info(key TEXT PRIMARY KEY, value TEXT NOT NULL)",
    )
}
