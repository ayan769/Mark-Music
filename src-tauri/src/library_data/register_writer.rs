use super::{
    actor::Lease,
    causal::{Candidate, Cell, Dot, Register},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Default, Serialize, Deserialize)]
struct Writer {
    instance: String,
    sequence: u64,
    revision: u64,
}

fn writer(c: &Connection, key: &str) -> Result<Writer, String> {
    let raw: Option<String> = c
        .query_row("SELECT value FROM sync_info WHERE key=?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .map_err(err)?;
    raw.map(|json| serde_json::from_str(&json).map_err(err))
        .transpose()
        .map(Option::unwrap_or_default)
}

pub(super) fn edit_register(
    c: &Connection,
    root: &Path,
    namespace: &'static str,
    writer_key: &'static str,
    register: &mut Register,
    cell: Cell,
) -> Result<(), String> {
    let mut state = writer(c, writer_key)?;
    if state.instance.is_empty() {
        state.instance = uuid::Uuid::new_v4().to_string();
    }
    let installation = installation(root)?;
    let open = |instance: &str| {
        Lease::open(
            &root
                .join(writer_key)
                .join(format!("{installation}-{instance}")),
            instance,
        )
    };
    let mut lease = open(&state.instance)?;
    if !lease.consistent(&BTreeMap::from([(namespace.into(), state.sequence)])) {
        state.instance = uuid::Uuid::new_v4().to_string();
        state.sequence = 0;
        lease = open(&state.instance)?;
    }
    let next = state.sequence.checked_add(1).ok_or("本地操作序号耗尽")?;
    lease.reserve(namespace, state.sequence, next)?;
    let dot = Dot {
        actor: lease.actor().into(),
        seq: next,
    };
    register.seen.insert(&dot);
    register.values = vec![Candidate { dot, cell }];

    state.sequence = next;
    state.revision = state.revision.checked_add(1).ok_or("本地版本耗尽")?;
    c.execute(
        "INSERT INTO sync_info(key,value) VALUES(?1,?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![writer_key, serde_json::to_string(&state).map_err(err)?],
    )
    .map_err(err)?;
    Ok(())
}

pub(super) fn installation(root: &Path) -> Result<String, String> {
    use std::io::Write;
    let path = root.join("sync-installation");
    match std::fs::read_to_string(&path) {
        Ok(id) if uuid::Uuid::parse_str(&id).is_ok() => Ok(id),
        Ok(_) => Err("本地资料安装标识损坏".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let id = uuid::Uuid::new_v4().to_string();
            match std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)
            {
                Ok(mut file) => {
                    file.write_all(id.as_bytes()).map_err(err)?;
                    file.sync_all().map_err(err)?;
                    Ok(id)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => installation(root),
                Err(e) => Err(err(e)),
            }
        }
        Err(e) => Err(err(e)),
    }
}
