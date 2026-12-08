//! Account-scoped playlist order.
use super::{
    causal::{self, Cell, Register},
    identity, register_writer,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};

const KEY_PREFIX: &str = "import-playlist-order:";
const MAX_ITEMS: usize = 10_000;

fn invalid(message: impl ToString) -> rusqlite::Error {
    rusqlite::Error::InvalidParameterName(message.to_string())
}

fn read(c: &Connection, playlist: &str) -> rusqlite::Result<Register> {
    let raw: Option<String> = c
        .query_row(
            "SELECT value FROM sync_info WHERE key=?1",
            [format!("{KEY_PREFIX}{playlist}")],
            |row| row.get(0),
        )
        .optional()?;
    raw.map(|json| serde_json::from_str(&json).map_err(invalid))
        .transpose()
        .map(Option::unwrap_or_default)
}

fn write(c: &Connection, playlist: &str, register: &Register) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO sync_info(key,value) VALUES(?1,?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        (
            format!("{KEY_PREFIX}{playlist}"),
            serde_json::to_string(register).map_err(invalid)?,
        ),
    )?;
    Ok(())
}

fn selected(register: &Register) -> Option<&Cell> {
    register.values.last().map(|candidate| &candidate.cell)
}

fn validate(value: &Value) -> Result<(), String> {
    let Some(items) = value.as_array().filter(|ids| ids.len() <= MAX_ITEMS) else {
        return Err("导入歌单排序记录无效".into());
    };
    let mut seen = BTreeSet::new();
    for item in items {
        let id = item
            .as_str()
            .filter(|id| {
                id.strip_prefix("entry:").is_some_and(causal::valid_hash)
                    || (id.len() <= 160
                        && identity::track_identity(id).is_some_and(|(bvid, _)| bvid.len() > 2))
            })
            .ok_or("导入歌单排序包含无效条目")?;
        if !seen.insert(id) {
            return Err("导入歌单排序包含重复条目".into());
        }
    }
    Ok(())
}

pub(crate) fn positions(c: &Connection, playlist: &str) -> rusqlite::Result<Option<Vec<String>>> {
    match selected(&read(c, playlist)?) {
        Some(Cell::Value(order)) => serde_json::from_value(order.clone())
            .map(Some)
            .map_err(invalid),
        _ => Ok(None),
    }
}

pub(crate) fn save(
    c: &Connection,
    root: &Path,
    playlist: &str,
    ordered: &[String],
) -> rusqlite::Result<()> {
    let local_id = playlist.strip_prefix("import:").unwrap_or_default();
    if local_id.is_empty() || playlist.len() > 100 || local_id.contains(['|', '\r', '\n', '\0']) {
        return Err(invalid("导入歌单排序键无效"));
    }
    let value = serde_json::to_value(ordered).map_err(invalid)?;
    validate(&value).map_err(invalid)?;
    let mut register = read(c, playlist)?;
    let cell = Cell::Value(value);
    if register.values.len() == 1 && selected(&register) == Some(&cell) {
        return Ok(());
    }
    // The caller's transaction covers the order edit and the corresponding local list update.
    register_writer::edit_register(
        c,
        root,
        "import-playlist-order-v1",
        "import-playlist-order-writer",
        &mut register,
        cell,
    )
    .map_err(invalid)?;
    write(c, playlist, &register)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::repositories::imported_entries::deterministic_id;
    use serde_json::json;
    const PLAYLIST: &str = "import:8076ad4b-2861-4be1-8b08-a6a0fb0b0579";
    const TRACK: &str = "bilibili:BV1qFuQz2EVx:235";
    #[test]
    fn wire_format_preserves_entry_and_track_keys_and_rejects_invalid_values() {
        let slot = deterministic_id(PLAYLIST, 3);
        assert!(validate(&json!([slot, TRACK])).is_ok());
        assert!(validate(&json!([])).is_ok());
        assert!(validate(&json!([TRACK, TRACK])).is_err());
        let upper_hash = format!("entry:{}", slot["entry:".len()..].to_ascii_uppercase());
        assert!(validate(&json!([upper_hash])).is_err());
        for invalid in [
            "entry:123",
            "bilibili:BV1qFuQz2EVx:0235",
            "bilibili:BV1qFuQz2EVx:+235",
            "bilibili:BV1qFuQz2EVx:0",
            "bilibili:BV1qFuQz2EVx:235:1",
            "bilibili:BV:235",
        ] {
            assert!(validate(&json!([invalid])).is_err(), "{invalid}");
        }
    }
}
