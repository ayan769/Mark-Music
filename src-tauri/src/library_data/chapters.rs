//! Account-scoped chapters.
use super::{
    causal::{self, Cell, Register},
    register_writer,
};
use crate::infrastructure::database::{Database, account_session};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_CHAPTERS: usize = 200;
const MAX_TITLE_CHARS: usize = 160;
const MAX_START_MS: u64 = 9_007_199_254_740_991;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedChapter {
    pub start_ms: u64,
    pub title: String,
}

#[derive(Debug, Serialize)]
pub struct SavedChapters {
    pub session: String,
    pub revision: String,
    pub chapters: Option<Vec<SavedChapter>>,
}

fn valid_key(bvid: &str, cid: i64) -> bool {
    cid > 0
        && bvid.len() == 12
        && bvid.starts_with("BV")
        && bvid.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn validate_list(chapters: &[SavedChapter]) -> Result<(), String> {
    if chapters.is_empty()
        || chapters.len() > MAX_CHAPTERS
        || chapters
            .windows(2)
            .any(|pair| pair[0].start_ms >= pair[1].start_ms)
        || chapters.iter().any(|chapter| {
            chapter.start_ms > MAX_START_MS
                || chapter.title.is_empty()
                || chapter.title.trim() != chapter.title
                || chapter.title.contains(['\r', '\n', '\0'])
                || chapter.title.chars().count() > MAX_TITLE_CHARS
        })
    {
        return Err("章节的时间或标题无效".into());
    }
    Ok(())
}

fn read_register(c: &Connection, bvid: &str, cid: i64) -> Result<Register, String> {
    let raw: Option<String> = c
        .query_row(
            "SELECT register_json FROM saved_chapters WHERE bvid=?1 AND cid=?2",
            params![bvid, cid],
            |row| row.get(0),
        )
        .optional()
        .map_err(err)?;
    raw.map(|json| serde_json::from_str(&json).map_err(err))
        .transpose()
        .map(Option::unwrap_or_default)
}

fn write_register(c: &Connection, bvid: &str, cid: i64, value: &Register) -> Result<(), String> {
    c.execute(
        "INSERT INTO saved_chapters(bvid,cid,register_json) VALUES(?1,?2,?3)
         ON CONFLICT(bvid,cid) DO UPDATE SET register_json=excluded.register_json",
        params![bvid, cid, serde_json::to_string(value).map_err(err)?],
    )
    .map_err(err)?;
    Ok(())
}

fn selected(register: &Register) -> Option<&Cell> {
    // Causal merging removes superseded operations. Concurrent deletion wins over
    // edits, and concurrent edits select a whole list by the register's stable order.
    register
        .values
        .iter()
        .find(|candidate| candidate.cell == Cell::Missing)
        .or_else(|| register.values.last())
        .map(|candidate| &candidate.cell)
}

fn revision(register: &Register) -> Result<String, String> {
    Ok(causal::hash(&serde_json::to_vec(register).map_err(err)?))
}

fn snapshot(session: String, register: &Register) -> Result<SavedChapters, String> {
    let chapters = match selected(register) {
        Some(Cell::Value(value)) => {
            Some(serde_json::from_value::<Vec<SavedChapter>>(value.clone()).map_err(err)?)
        }
        Some(Cell::Missing) | None => None,
    };
    Ok(SavedChapters {
        session,
        revision: revision(register)?,
        chapters,
    })
}

pub fn get(db: &Database, bvid: &str, cid: i64) -> Result<SavedChapters, String> {
    if !valid_key(bvid, cid) {
        return Err("章节对应的视频分 P 无效".into());
    }
    let c = db.0.lock().map_err(|_| "数据库正忙")?;
    snapshot(
        account_session(&c).map_err(err)?,
        &read_register(&c, bvid, cid)?,
    )
}

pub fn save(
    db: &Database,
    bvid: &str,
    cid: i64,
    expected_session: &str,
    expected_revision: &str,
    chapters: Option<Vec<SavedChapter>>,
) -> Result<SavedChapters, String> {
    if !valid_key(bvid, cid) {
        return Err("章节对应的视频分 P 无效".into());
    }
    let cell = if let Some(chapters) = chapters {
        validate_list(&chapters)?;
        Cell::Value(serde_json::to_value(chapters).map_err(err)?)
    } else {
        Cell::Missing
    };
    let c = db.0.lock().map_err(|_| "数据库正忙")?;
    let session = account_session(&c).map_err(err)?;
    if session != expected_session {
        return Err("账号已切换，请重新打开章节编辑".into());
    }
    let tx = c.unchecked_transaction().map_err(err)?;
    let mut register = read_register(&tx, bvid, cid)?;
    if revision(&register)? != expected_revision {
        return Err("章节已在别处修改，请重新打开编辑".into());
    }
    if (register.values.is_empty() && cell == Cell::Missing)
        || (register.values.len() == 1 && register.values[0].cell == cell)
    {
        return snapshot(session, &register);
    }

    register_writer::edit_register(
        &tx,
        &db.1,
        "chapters-v1",
        "chapters-writer",
        &mut register,
        cell,
    )?;
    write_register(&tx, bvid, cid, &register)?;
    let result = snapshot(session, &register)?;
    tx.commit().map_err(err)?;
    Ok(result)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct BackupChapter {
    bvid: String,
    cid: i64,
    pub(super) chapters: Vec<SavedChapter>,
}

pub(super) fn backup(c: &Connection) -> Result<Vec<BackupChapter>, String> {
    let mut q = c
        .prepare("SELECT bvid,cid,register_json FROM saved_chapters ORDER BY bvid,cid")
        .map_err(err)?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(err)?;
    let mut entries = Vec::new();
    for row in rows {
        let (bvid, cid, raw) = row.map_err(err)?;
        let register = serde_json::from_str(&raw).map_err(err)?;
        if let Some(chapters) = snapshot(String::new(), &register)?.chapters {
            entries.push(BackupChapter {
                bvid,
                cid,
                chapters,
            });
        }
    }
    Ok(entries)
}

pub(super) fn validate_backup(entries: &[BackupChapter]) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    for entry in entries {
        if !valid_key(&entry.bvid, entry.cid) || !keys.insert((&entry.bvid, entry.cid)) {
            return Err("备份的章节对应的视频无效".into());
        }
        validate_list(&entry.chapters)?;
    }
    Ok(())
}

pub(super) fn restore_backup(
    c: &Connection,
    root: &std::path::Path,
    entries: Vec<BackupChapter>,
    overwrite: bool,
) -> Result<(), String> {
    let mut values: BTreeMap<_, _> = entries
        .into_iter()
        .map(|entry| {
            (
                (entry.bvid, entry.cid),
                Cell::Value(serde_json::json!(entry.chapters)),
            )
        })
        .collect();
    if overwrite {
        for entry in backup(c)? {
            values
                .entry((entry.bvid, entry.cid))
                .or_insert(Cell::Missing);
        }
    }
    for ((bvid, cid), cell) in values {
        let mut current = read_register(c, &bvid, cid)?;
        if selected(&current) == Some(&cell) || (!overwrite && !current.values.is_empty()) {
            continue;
        }
        register_writer::edit_register(
            c,
            root,
            "chapters-v1",
            "chapters-writer",
            &mut current,
            cell,
        )?;
        write_register(c, &bvid, cid, &current)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::Mutex};
    const BV: &str = "BV1qFuQz2EVx";
    fn database() -> Database {
        let root = std::env::temp_dir().join(format!("chapters-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let c = Connection::open_in_memory().unwrap();
        crate::infrastructure::migrations::migrate(&c).unwrap();
        Database(Mutex::new(c), root)
    }

    fn list(title: &str) -> Vec<SavedChapter> {
        vec![
            SavedChapter {
                start_ms: 0,
                title: title.to_owned(),
            },
            SavedChapter {
                start_ms: 3_652_000,
                title: "跨小时的续帖".into(),
            },
        ]
    }

    fn edit_part(db: &Database, cid: i64, chapters: Option<Vec<SavedChapter>>) -> SavedChapters {
        let old = get(db, BV, cid).unwrap();
        save(db, BV, cid, &old.session, &old.revision, chapters).unwrap()
    }

    fn edit(db: &Database, chapters: Option<Vec<SavedChapter>>) -> SavedChapters {
        edit_part(db, 1, chapters)
    }

    #[test]
    fn saved_chapters_require_current_revision_and_account_session() {
        let db = database();
        let initial = get(&db, BV, 1).unwrap();
        assert!(initial.chapters.is_none());
        assert!(
            save(
                &db,
                BV,
                1,
                &initial.session,
                &initial.revision,
                Some(vec![])
            )
            .is_err()
        );
        let mut invalid = list("段名");
        invalid[1].start_ms = invalid[0].start_ms;
        assert!(
            save(
                &db,
                BV,
                1,
                &initial.session,
                &initial.revision,
                Some(invalid)
            )
            .is_err()
        );
        let saved = edit(&db, Some(list("我的段名")));
        assert!(get(&db, BV, 2).unwrap().chapters.is_none());
        assert!(save(&db, BV, 1, &initial.session, &initial.revision, None).is_err());
        assert_eq!(edit(&db, saved.chapters.clone()).revision, saved.revision);
        db.0.lock()
            .unwrap()
            .execute_batch("DROP TABLE temp.account_session")
            .unwrap();
        let reopened = get(&db, BV, 1).unwrap();
        assert_ne!(saved.session, reopened.session);
        assert!(save(&db, BV, 1, &saved.session, &saved.revision, None).is_err());
        assert_eq!(reopened.chapters, Some(list("我的段名")));
        fs::remove_dir_all(db.1).unwrap();
    }
}
