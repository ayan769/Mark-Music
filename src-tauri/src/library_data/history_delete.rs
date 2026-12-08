use crate::infrastructure::{
    database::{Database, account_session},
    repositories::{library::LibraryRepository, track_cleanup::collect_unreferenced},
};
use rusqlite::Connection;

pub(super) fn check_session(c: &Connection, expected: &str) -> Result<(), String> {
    if account_session(c).map_err(err)? != expected {
        return Err("账号已切换，请重试".into());
    }
    Ok(())
}

pub(super) fn remove_rows(c: &Connection, ids: &[String]) -> Result<usize, String> {
    let (removed, candidates) = unlink_rows(c, ids)?;
    collect_unreferenced(c, &candidates).map_err(err)?;
    Ok(removed)
}

pub(super) fn unlink_rows(c: &Connection, ids: &[String]) -> Result<(usize, Vec<String>), String> {
    let mut existing = c
        .prepare("SELECT 1 FROM play_history WHERE track_id=?1 LIMIT 1")
        .map_err(err)?;
    let mut candidates = Vec::new();
    for id in ids {
        if existing.exists([id]).map_err(err)? {
            candidates.push(id.clone());
        }
    }
    let removed = LibraryRepository::remove_history(c, &candidates).map_err(err)?;
    Ok((removed, candidates))
}

pub(crate) fn remove_local(db: &Database, ids: &[String], session: &str) -> Result<usize, String> {
    let c = db.0.lock().map_err(|_| "数据库正忙")?;
    let tx = c.unchecked_transaction().map_err(err)?;
    check_session(&tx, session)?;
    let removed = remove_rows(&tx, ids)?;
    tx.commit().map_err(err)?;
    Ok(removed)
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
