//! Local filters scoped to video parts and collections.
use super::{
    actor::Lease,
    causal::{Candidate, Cell, Dot, Register},
    register_writer,
};
use crate::infrastructure::database::{Database, account_session};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub scope: String,
    pub target: String,
    pub hidden: bool,
}
fn valid(scope: &str, target: &str) -> bool {
    let bv = |s: &str| {
        s.len() == 12 && s.starts_with("BV") && s.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    let positive = |s: &str| s.parse::<i64>().is_ok_and(|n| n > 0 && n.to_string() == s);
    if let Some(video) = scope.strip_prefix("video:") {
        return bv(video) && target.strip_prefix("cid:").is_some_and(positive);
    }
    scope.strip_prefix("season:").is_some_and(|ids| {
        let ids = ids.split(':').collect::<Vec<_>>();
        ids.len() == 2 && ids.iter().all(|s| positive(s))
    }) && bv(target)
}
pub(super) fn hidden(r: &Register) -> bool {
    r.values.iter().any(|v| v.cell == Cell::Value(true.into()))
}
pub fn rules(c: &Connection) -> Result<Vec<Rule>, String> {
    let mut q = c
        .prepare("SELECT scope,target,register FROM content_visibility ORDER BY scope,target")
        .map_err(err)?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(err)?;
    rows.map(|r| {
        let (s, t, j) = r.map_err(err)?;
        let reg: Register = serde_json::from_str(&j).map_err(err)?;
        Ok(Rule {
            scope: s,
            target: t,
            hidden: hidden(&reg),
        })
    })
    .collect()
}
fn get(c: &Connection, key: &str) -> Result<Option<String>, String> {
    c.query_row(
        "SELECT value FROM visibility_runtime WHERE key=?1",
        [key],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
}
fn put(c: &Connection, key: &str, value: &str) -> Result<(), String> {
    c.execute("INSERT INTO visibility_runtime VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,value]).map_err(err)?;
    Ok(())
}
fn read_reg(c: &Connection, s: &str, t: &str) -> Result<Register, String> {
    let raw: Option<String> = c
        .query_row(
            "SELECT register FROM content_visibility WHERE scope=?1 AND target=?2",
            params![s, t],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    raw.map(|j| serde_json::from_str(&j).map_err(err))
        .transpose()
        .map(|r| r.unwrap_or_default())
}
pub fn save(db: &Database, expected: &str, changes: &[Rule]) -> Result<(), String> {
    validate_backup(changes)?;
    let c = db.0.lock().map_err(|_| "数据库正忙")?;
    if account_session(&c).map_err(err)? != expected {
        return Err("账号已切换，请重新操作".into());
    }
    let tx = c.unchecked_transaction().map_err(err)?;
    save_rules(&tx, &db.1, changes)?;
    tx.commit().map_err(err)
}

pub(super) fn validate_backup(changes: &[Rule]) -> Result<(), String> {
    if changes.len() > 10000
        || changes.iter().any(|r| !valid(&r.scope, &r.target))
        || changes
            .iter()
            .map(|r| (&r.scope, &r.target))
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != changes.len()
    {
        return Err("隐藏规则无效".into());
    }
    Ok(())
}

pub(super) fn restore_backup(
    c: &Connection,
    root: &std::path::Path,
    incoming: Vec<Rule>,
    overwrite: bool,
) -> Result<(), String> {
    let mut rules: BTreeMap<_, _> = incoming
        .into_iter()
        .map(|r| ((r.scope.clone(), r.target.clone()), r))
        .collect();
    for mut current in self::rules(c)? {
        let key = (current.scope.clone(), current.target.clone());
        if overwrite {
            if current.hidden {
                current.hidden = false;
                rules.entry(key).or_insert(current);
            }
        } else {
            rules.remove(&key);
        }
    }
    save_rules(c, root, &rules.into_values().collect::<Vec<_>>())
}

fn save_rules(c: &Connection, root: &std::path::Path, changes: &[Rule]) -> Result<(), String> {
    let mut instance = get(c, "instance")?.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let installation = register_writer::installation(root)?;
    let mut seq = get(c, "sequence")?
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let path = |i: &str| {
        root.join("visibility-writer")
            .join(format!("{installation}-{i}"))
    };
    let mut lease = Lease::open(&path(&instance), &instance)?;
    if !lease.consistent(&BTreeMap::from([("visibility".into(), seq)])) {
        instance = uuid::Uuid::new_v4().to_string();
        seq = 0;
        lease = Lease::open(&path(&instance), &instance)?;
    }
    let effective = changes
        .iter()
        .filter_map(|r| match read_reg(c, &r.scope, &r.target) {
            Ok(reg)
                if !reg.values.is_empty()
                    && reg
                        .values
                        .iter()
                        .all(|v| v.cell == Cell::Value(r.hidden.into())) =>
            {
                None
            }
            other => Some(other.map(|reg| (r, reg))),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if effective.is_empty() {
        return Ok(());
    }
    let next = seq.checked_add(1).ok_or("隐藏操作序号耗尽")?;
    lease.reserve("visibility", seq, next)?;
    for (rule, reg) in effective {
        let dot = Dot {
            actor: lease.actor().into(),
            seq: next,
        };
        let mut seen = reg.seen;
        seen.insert(&dot);
        let r = Register {
            seen,
            values: vec![Candidate {
                dot,
                cell: Cell::Value(rule.hidden.into()),
            }],
        };
        c.execute("INSERT INTO content_visibility VALUES(?1,?2,?3) ON CONFLICT(scope,target) DO UPDATE SET register=excluded.register",params![rule.scope,rule.target,serde_json::to_string(&r).map_err(err)?]).map_err(err)?;
    }
    let revision = get(c, "revision")?
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("隐藏规则版本耗尽")?;
    put(c, "revision", &revision.to_string())?;
    put(c, "instance", &instance)?;
    put(c, "sequence", &next.to_string())?;
    Ok(())
}
pub fn allowed(c: &Connection, bvid: &str, cid: i64, season: Option<&str>) -> Result<bool, String> {
    if season.is_some_and(|s| s.starts_with("season:"))
        && hidden(&read_reg(c, season.unwrap(), bvid)?)
    {
        return Ok(false);
    }
    Ok(!hidden(&read_reg(
        c,
        &format!("video:{bvid}"),
        &format!("cid:{cid}"),
    )?))
}
#[cfg(test)]
mod tests {
    use super::*;
    const BV: &str = "BV1QrSeY2ETh";
    fn device() -> Database {
        let root = std::env::temp_dir().join(format!("visibility-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let c = Connection::open_in_memory().unwrap();
        crate::infrastructure::migrations::migrate(&c).unwrap();
        Database(std::sync::Mutex::new(c), root)
    }
    fn edit(db: &Database, value: bool) {
        let session = {
            let c = db.0.lock().unwrap();
            account_session(&c).unwrap()
        };
        save(
            db,
            &session,
            &[Rule {
                scope: format!("video:{BV}"),
                target: "cid:1".into(),
                hidden: value,
            }],
        )
        .unwrap()
    }
    fn state(db: &Database) -> Register {
        read_reg(&db.0.lock().unwrap(), &format!("video:{BV}"), "cid:1").unwrap()
    }
    #[test]
    fn source_identity_scope_and_account_session_are_preserved() {
        let db = device();
        edit(&db, true);
        let c = db.0.lock().unwrap();
        assert!(!allowed(&c, BV, 1, None).unwrap());
        assert!(allowed(&c, BV, 2, None).unwrap());
        assert!(allowed(&c, "BVanother", 1, None).unwrap());
        drop(c);
        let revision = get(&db.0.lock().unwrap(), "revision").unwrap();
        edit(&db, true);
        assert_eq!(get(&db.0.lock().unwrap(), "revision").unwrap(), revision);
        assert!(
            save(
                &db,
                "stale-session",
                &[Rule {
                    scope: format!("video:{BV}"),
                    target: "cid:1".into(),
                    hidden: false
                }]
            )
            .is_err()
        );
        assert!(hidden(&state(&db)));
        let session = account_session(&db.0.lock().unwrap()).unwrap();
        assert!(
            save(
                &db,
                &session,
                &[Rule {
                    scope: format!("video:{BV}"),
                    target: "cid:01".into(),
                    hidden: false
                }]
            )
            .is_err()
        );
        save(
            &db,
            &session,
            &[Rule {
                scope: "season:1:2".into(),
                target: BV.into(),
                hidden: true,
            }],
        )
        .unwrap();
        let c = db.0.lock().unwrap();
        assert!(!allowed(&c, BV, 999, Some("season:1:2")).unwrap());
        assert!(allowed(&c, BV, 999, Some("season:1:3")).unwrap());
        drop(c);
        std::fs::remove_dir_all(db.1).unwrap();
    }
    #[test]
    fn sqlite_rollback_rotates_writer_instead_of_reusing_an_operation_dot() {
        let db = device();
        edit(&db, true);
        let old = state(&db).values[0].dot.actor.clone();
        edit(&db, false);
        put(&db.0.lock().unwrap(), "sequence", "0").unwrap();
        edit(&db, true);
        assert_ne!(state(&db).values[0].dot.actor, old);
        std::fs::remove_dir_all(db.1).unwrap();
    }
}
