//! Local listening history, totals and retention.
use crate::infrastructure::database::Database;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Write};
type Seconds = BTreeMap<String, f64>;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bucket {
    pub(super) schema: u32,
    pub(super) uid: String,
    pub(super) source: String,
    pub(super) month: String,
    pub(super) revision: u64,
    #[serde(default)]
    pub(super) plays: Seconds,
    #[serde(default)]
    pub(super) day_plays: Seconds,
    #[serde(default)]
    pub(super) daily_plays: BTreeMap<String, Seconds>,
    pub(super) tracks: Seconds,
    pub(super) days: Seconds,
    pub(super) daily: BTreeMap<String, Seconds>,
    #[serde(default)]
    pub(super) names: BTreeMap<String, (String, String)>,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn init(c: &Connection, directory: &std::path::Path, uid: &str) -> Result<String, String> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS listening_buckets(source TEXT NOT NULL,month TEXT NOT NULL,json TEXT NOT NULL,owned INTEGER NOT NULL DEFAULT 0,dirty INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(source,month)); CREATE TABLE IF NOT EXISTS listening_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);").map_err(err)?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS listening_source_totals(source TEXT PRIMARY KEY,seconds REAL NOT NULL); CREATE TRIGGER IF NOT EXISTS listening_bucket_insert AFTER INSERT ON listening_buckets BEGIN INSERT INTO listening_source_totals VALUES(new.source,COALESCE((SELECT SUM(value) FROM json_each(new.json,'$.days')),0)) ON CONFLICT(source) DO UPDATE SET seconds=seconds+excluded.seconds; END; CREATE TRIGGER IF NOT EXISTS listening_bucket_update AFTER UPDATE OF json ON listening_buckets BEGIN UPDATE listening_source_totals SET seconds=seconds+COALESCE((SELECT SUM(value) FROM json_each(new.json,'$.days')),0)-COALESCE((SELECT SUM(value) FROM json_each(old.json,'$.days')),0) WHERE source=new.source; END;").map_err(err)?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS listening_sessions(id TEXT PRIMARY KEY,track TEXT NOT NULL,seconds REAL NOT NULL,counted INTEGER NOT NULL,updated INTEGER NOT NULL);").map_err(err)?;
    // Installation identity lives outside exported/copied databases. A restored database cannot resume an old writer.
    let path = directory.join("statistics-installation");
    let installation = match std::fs::read_to_string(&path) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            use std::fs::OpenOptions;
            let id = uuid::Uuid::new_v4().to_string();
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    f.write_all(id.as_bytes()).map_err(err)?;
                    id
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    std::fs::read_to_string(&path).map_err(err)?
                }
                Err(e) => return Err(err(e)),
            }
        }
        Err(e) => return Err(err(e)),
    };
    let owner: Option<String> = c
        .query_row(
            "SELECT value FROM listening_meta WHERE key='installation'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if owner.as_deref() != Some(&installation) {
        c.execute("UPDATE listening_buckets SET owned=0,dirty=0", [])
            .map_err(err)?;
        for (k, v) in [
            ("installation", installation),
            ("source", uuid::Uuid::new_v4().to_string()),
        ] {
            c.execute("INSERT INTO listening_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![k,v]).map_err(err)?;
        }
    }
    let source: String = c
        .query_row(
            "SELECT value FROM listening_meta WHERE key='source'",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let migrated: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM listening_meta WHERE key='migrated')",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !migrated {
        let mut b = Bucket {
            schema: 1,
            uid: uid.into(),
            source: source.clone(),
            month: "baseline".into(),
            revision: 1,
            ..Default::default()
        };
        for (table, key, target) in [
            ("listening_totals", "track_id", &mut b.tracks),
            ("listening_days", "day", &mut b.days),
        ] {
            let mut q = c
                .prepare(&format!("SELECT {key},seconds FROM {table}"))
                .map_err(err)?;
            for row in q
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))
                .map_err(err)?
            {
                let (k, v) = row.map_err(err)?;
                target.insert(k, v);
            }
        }
        let mut q = c
            .prepare("SELECT day,track_id,seconds FROM listening_daily")
            .map_err(err)?;
        for row in q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                ))
            })
            .map_err(err)?
        {
            let (d, t, v) = row.map_err(err)?;
            b.daily.entry(d).or_default().insert(t, v);
        }
        for id in b.tracks.keys() {
            if let Ok(name)=c.query_row("SELECT COALESCE(m.title,t.title),COALESCE(m.artist,t.artist,'') FROM tracks t LEFT JOIN metadata_overrides m ON m.track_id=t.id WHERE t.id=?1",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))){b.names.insert(id.clone(),name);}
        }
        if !b.tracks.is_empty() {
            save(c, &b, true, true)?;
        }
        c.execute("INSERT INTO listening_meta VALUES('migrated','1')", [])
            .map_err(err)?;
    }
    Ok(source)
}
pub(super) fn save(c: &Connection, b: &Bucket, owned: bool, dirty: bool) -> Result<(), String> {
    c.execute("INSERT INTO listening_buckets VALUES(?1,?2,?3,?4,?5) ON CONFLICT(source,month) DO UPDATE SET json=excluded.json,owned=excluded.owned,dirty=excluded.dirty",params![b.source,b.month,serde_json::to_string(b).map_err(err)?,owned,dirty]).map_err(err)?;
    Ok(())
}
pub(super) fn load(c: &Connection, source: &str, month: &str) -> Result<Option<Bucket>, String> {
    c.query_row(
        "SELECT json FROM listening_buckets WHERE source=?1 AND month=?2",
        params![source, month],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map_err(err)?
    .map(|s| serde_json::from_str(&s).map_err(err))
    .transpose()
}
pub fn record(
    c: &Connection,
    directory: &std::path::Path,
    uid: &str,
    id: &str,
    seconds: f64,
    observed_at: Option<f64>,
    session: Option<&str>,
) -> Result<(), String> {
    init(c, directory, uid)?;
    let source = meta(c, "source")?.ok_or("统计来源丢失")?;
    let now: f64 = c
        .query_row("SELECT (julianday('now')-2440587.5)*86400.0", [], |r| {
            r.get(0)
        })
        .map_err(err)?;
    let end = observed_at.unwrap_or(now);
    if !end.is_finite() || end < 0.0 || !seconds.is_finite() || seconds <= 0.0 || seconds > 300.0 {
        return Err("统计采样无效".into());
    }
    let mut count_play = false;
    if let Some(session) = session.filter(|s| s.len() <= 200 && !s.is_empty()) {
        let previous: Option<(String, f64, bool)> = c
            .query_row(
                "SELECT track,seconds,counted FROM listening_sessions WHERE id=?1",
                [session],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(err)?;
        let (track, elapsed, counted) = previous.unwrap_or((id.into(), 0.0, false));
        if track == id {
            let duration = c
                .query_row(
                    "SELECT duration_seconds FROM tracks WHERE id=?1",
                    [id],
                    |r| r.get::<_, f64>(0),
                )
                .unwrap_or(0.0);
            let threshold = if duration > 0.0 {
                30.0f64.min(duration / 2.0)
            } else {
                30.0
            };
            count_play = !counted && elapsed + seconds >= threshold;
            c.execute("INSERT INTO listening_sessions VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET seconds=excluded.seconds,counted=excluded.counted,updated=excluded.updated",params![session,id,elapsed+seconds,counted||count_play,end as i64]).map_err(err)?;
            c.execute("DELETE FROM listening_sessions WHERE id NOT IN (SELECT id FROM listening_sessions ORDER BY updated DESC LIMIT 2000)",[]).map_err(err)?;
        }
    }
    let mut start = end - seconds;
    while start < end {
        // Fixed account calendar (UTC+08:00); split elapsed samples at midnight, including month boundaries.
        let (day,next):(String,f64)=c.query_row("SELECT date(?1,'unixepoch','+8 hours'),unixepoch(date(?1,'unixepoch','+8 hours','+1 day'),'-8 hours')",[start],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
        let stop = end.min(next);
        if stop <= start {
            return Err("统计日期无效".into());
        }
        let month = &day[..7];
        let count_day = day.clone();
        let mut b = load(c, &source, month)?.unwrap_or(Bucket {
            schema: 1,
            uid: uid.into(),
            source: source.clone(),
            month: month.into(),
            ..Default::default()
        });
        let value = stop - start;
        *b.tracks.entry(id.into()).or_default() += value;
        *b.days.entry(day.clone()).or_default() += value;
        *b.daily
            .entry(day)
            .or_default()
            .entry(id.into())
            .or_default() += value;
        if count_play && stop == end {
            *b.plays.entry(id.into()).or_default() += 1.0;
            *b.day_plays.entry(count_day.clone()).or_default() += 1.0;
            *b.daily_plays
                .entry(count_day)
                .or_default()
                .entry(id.into())
                .or_default() += 1.0;
        }
        b.revision += 1;
        if !b.names.contains_key(id)
            && let Ok(name)=c.query_row("SELECT COALESCE(m.title,t.title),COALESCE(m.artist,t.artist,'') FROM tracks t LEFT JOIN metadata_overrides m ON m.track_id=t.id WHERE t.id=?1",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))) {b.names.insert(id.into(),name);}
        save(c, &b, true, true)?;
        start = stop;
    }
    Ok(())
}
pub(super) fn buckets(c: &Connection) -> Result<Vec<Bucket>, String> {
    let mut q = c
        .prepare("SELECT json FROM listening_buckets")
        .map_err(err)?;
    q.query_map([], |r| r.get::<_, String>(0))
        .map_err(err)?
        .map(|s| serde_json::from_str(&s.map_err(err)?).map_err(err))
        .collect()
}
pub fn query(c: &Connection, directory: &std::path::Path, uid: &str) -> Result<Value, String> {
    let tx = c.unchecked_transaction().map_err(err)?;
    init(c, directory, uid)?;
    tx.commit().map_err(err)?;
    let (week,month,year,today):(String,String,String,String)=c.query_row("SELECT date('now','+8 hours','weekday 0','-6 days'),strftime('%Y-%m','now','+8 hours'),strftime('%Y','now','+8 hours'),date('now','+8 hours')",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(err)?;
    let cutoff: String = c
        .query_row("SELECT date('now','+8 hours','-90 days')", [], |r| r.get(0))
        .map_err(err)?;
    for mut b in buckets(c)? {
        let before = b.daily.len();
        b.daily.retain(|d, _| d >= &cutoff);
        b.daily_plays.retain(|d, _| d >= &cutoff);
        if before != b.daily.len() {
            let owned: bool = c
                .query_row(
                    "SELECT owned FROM listening_buckets WHERE source=?1 AND month=?2",
                    params![b.source, b.month],
                    |r| r.get(0),
                )
                .map_err(err)?;
            if owned {
                b.revision += 1;
            }
            save(c, &b, owned, owned)?;
        }
    }
    let all = buckets(c)?;
    let mut result = json!({});
    let mut names = BTreeMap::new();
    let mut daily = Seconds::new();
    for b in &all {
        names.extend(b.names.clone());
        for (d, s) in &b.days {
            *daily.entry(d.clone()).or_default() += s;
        }
    }
    for period in ["week", "month", "year", "total"] {
        let mut plays = 0.0;
        let mut tracks = Seconds::new();
        let mut days = Seconds::new();
        for b in &all {
            if period == "total"
                || (b.month != "baseline"
                    && ((period == "month" && b.month == month)
                        || (period == "year" && b.month.starts_with(&year))))
            {
                plays += b.plays.values().sum::<f64>();
                for (t, s) in &b.tracks {
                    *tracks.entry(t.clone()).or_default() += s;
                }
                for (d, s) in &b.days {
                    *days.entry(d.clone()).or_default() += s;
                }
            } else if period == "week" || b.month == "baseline" {
                for (d, n) in &b.day_plays {
                    if d <= &today
                        && match period {
                            "week" => d >= &week,
                            "month" => d.starts_with(&month),
                            "year" => d.starts_with(&year),
                            _ => false,
                        }
                    {
                        plays += n;
                    }
                }
                for (d, s) in &b.days {
                    if d <= &today
                        && match period {
                            "week" => d >= &week,
                            "month" => d.starts_with(&month),
                            "year" => d.starts_with(&year),
                            _ => false,
                        }
                    {
                        *days.entry(d.clone()).or_default() += s;
                    }
                }
                for (d, ts) in &b.daily {
                    let in_range = d <= &today
                        && match period {
                            "week" => d >= &week,
                            "month" => d.starts_with(&month),
                            "year" => d.starts_with(&year),
                            _ => false,
                        };
                    if in_range {
                        for (t, s) in ts {
                            *tracks.entry(t.clone()).or_default() += s;
                        }
                    }
                }
            }
        }
        let seconds: f64 = if period == "total" {
            c.query_row(
                "SELECT COALESCE(SUM(seconds),0) FROM listening_source_totals",
                [],
                |r| r.get(0),
            )
            .map_err(err)?
        } else {
            days.values().sum()
        };
        let count = tracks.len();
        if period == "total" {
            result["preferences"] = preferences(c, &tracks, &names)?;
        }
        let mut top: Vec<_> = tracks.into_iter().collect();
        top.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let top:Vec<Value>=top.into_iter().take(50).map(|(id,seconds)|{
            let fallback=names.get(&id).cloned().unwrap_or(("已移除的歌曲".into(),String::new()));
            let (title,artist,cover)=c.query_row("SELECT COALESCE(m.title,t.title),COALESCE(m.artist,t.artist,''),COALESCE(m.cover_url,t.cover_url,'') FROM tracks t LEFT JOIN metadata_overrides m ON m.track_id=t.id WHERE t.id=?1",[&id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).unwrap_or((fallback.0,fallback.1,String::new()));
            // Cached source titles also cover statistics-only songs absent from this library.
            let context = crate::infrastructure::repositories::source_titles::get(c, &id).ok().flatten();
            let manual: Option<String> = c.query_row("SELECT NULLIF(title,'') FROM metadata_overrides WHERE track_id=?1",[&id],|r|r.get(0)).ok().flatten();
            let title = manual.clone().or_else(||context.as_ref().map(|ctx|ctx.title())).unwrap_or_else(||c.query_row("SELECT value FROM sync_info WHERE key='source-title:'||?1",[&id],|r|r.get::<_,String>(0)).unwrap_or(title));
            let uploader: String = c.query_row("SELECT COALESCE(uploader_name,'') FROM source_items WHERE id=?1",[&id],|r|r.get(0)).unwrap_or_default();
            json!({"id":id,"title":title,"artist":artist,"coverUrl":cover,"seconds":seconds,"titleOverridden":manual.is_some(),"sourceTitleContext":context,"uploaderName":uploader})
        }).collect();
        result[period] =
            json!({"seconds":seconds,"tracks":count,"days":days.len(),"plays":plays,"top":top});
    }
    result["daily"] = json!(
        daily
            .into_iter()
            .map(|(day, seconds)| json!({"day":day,"seconds":seconds}))
            .collect::<Vec<_>>()
    );
    result["timezone"] = json!("Asia/Shanghai");
    Ok(result)
}

fn tag_key(label: &str) -> (String, &str) {
    let label = label.trim();
    let lower = label.to_lowercase();
    match lower.as_str() {
        "原创曲" | "原创歌曲" => ("原创歌曲".into(), "原创歌曲"),
        "翻彈" | "翻弹" => ("翻弹".into(), "翻弹"),
        "ost" | "soundtrack" | "原聲帶" | "原声带" | "原声配乐" => {
            ("原声配乐".into(), "原声配乐")
        }
        "vocaloid" => ("vocaloid".into(), "VOCALOID"),
        _ => (lower, label),
    }
}

pub(crate) async fn hydrate_tags(
    database: &Database,
    provider: &crate::infrastructure::providers::bilibili::BilibiliProvider,
) -> Result<usize, String> {
    use crate::infrastructure::{database::account_session, providers::bilibili::valid_bvid};
    static HYDRATING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Ok(_running) = HYDRATING.try_lock() else {
        return Ok(0);
    };
    let (session, candidates) = {
        let c = database.0.lock().map_err(|_| "数据库正忙")?;
        let session = account_session(&c).map_err(err)?;
        let items = buckets(&c)?;
        let mut scores = Seconds::new();
        for (id, seconds) in items.into_iter().flat_map(|bucket| bucket.tracks) {
            let Some(bvid) = id
                .strip_prefix("bilibili:")
                .and_then(|id| id.split_once(':'))
                .map(|(bvid, _)| bvid)
            else {
                continue;
            };
            if valid_bvid(bvid) && seconds > 0.0 {
                *scores.entry(bvid.into()).or_default() += seconds;
            }
        }
        let mut checked = c
            .prepare(
                "SELECT substr(key,11) FROM sync_info WHERE key LIKE 'bili-tags:%'
            AND (COALESCE(json_extract(value,'$.checked'),0)>unixepoch()-2592000
                OR COALESCE(json_extract(value,'$.attempted'),0)>unixepoch()-1800)",
            )
            .map_err(err)?;
        let checked = checked
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(err)?
            .collect::<rusqlite::Result<std::collections::HashSet<_>>>()
            .map_err(err)?;
        let mut candidates: Vec<_> = scores
            .into_iter()
            .filter(|(bvid, _)| !checked.contains(bvid))
            .collect();
        candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        (session, candidates)
    };
    let mut changed = 0;
    for (bvid, _) in candidates.into_iter().take(5) {
        {
            let c = database.0.lock().map_err(|_| "数据库正忙")?;
            if account_session(&c).map_err(err)? != session {
                return Ok(0);
            }
        }
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(4),
            provider.video_tags(&bvid),
        )
        .await;
        if matches!(&result, Ok(Err(error)) if error.is_request_restricted()) {
            break;
        }
        let c = database.0.lock().map_err(|_| "数据库正忙")?;
        if account_session(&c).map_err(err)? != session {
            return Ok(0);
        }
        let tags = result.ok().and_then(Result::ok).map(|tags| {
            let mut seen = std::collections::HashSet::new();
            tags.iter()
                .map(|label| tag_key(label))
                .filter(|(key, label)| {
                    !key.is_empty() && label.chars().count() <= 40 && seen.insert(key.clone())
                })
                .take(20)
                .map(|(_, label)| label.to_owned())
                .collect::<Vec<_>>()
        });
        let mut cached = c
            .query_row(
                "SELECT value FROM sync_info WHERE key=?1",
                [format!("bili-tags:{bvid}")],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(err)?
            .and_then(|value| serde_json::from_str::<Value>(&value).ok())
            .unwrap_or_else(|| json!({}));
        let succeeded = tags.is_some();
        if let Some(tags) = tags {
            let next = json!(tags);
            if cached.get("tags") != Some(&next) {
                changed += 1;
            }
            cached["tags"] = next;
        }
        c.execute(
            "INSERT INTO sync_info(key,value) VALUES(?1,json_set(?2,?3,unixepoch()))
            ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![
                format!("bili-tags:{bvid}"),
                cached.to_string(),
                if succeeded {
                    "$.checked"
                } else {
                    "$.attempted"
                }
            ],
        )
        .map_err(err)?;
        if !succeeded {
            break;
        }
    }
    Ok(changed)
}

fn preferences(
    c: &Connection,
    tracks: &Seconds,
    names: &BTreeMap<String, (String, String)>,
) -> Result<Value, String> {
    let mut q = c
        .prepare(
            "SELECT COALESCE(NULLIF(m.artist,''),NULLIF(t.artist,''),''),s.uploader_id,
                COALESCE(s.uploader_name,''),s.source_title,t.title
         FROM tracks t JOIN source_items s ON s.id=t.source_item_id
         LEFT JOIN metadata_overrides m ON m.track_id=t.id WHERE t.id=?1",
        )
        .map_err(err)?;
    let mut tag_query = c
        .prepare(
            "SELECT substr(key,11),json_extract(value,'$.tags') FROM sync_info
        WHERE key LIKE 'bili-tags:%' AND json_type(value,'$.tags')='array'",
        )
        .map_err(err)?;
    let tags = tag_query
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?
        .filter_map(|row| {
            row.ok().and_then(|(bvid, value)| {
                serde_json::from_str::<Vec<String>>(&value)
                    .ok()
                    .map(|tags| (bvid, tags))
            })
        })
        .collect::<BTreeMap<_, _>>();
    let mut artists = BTreeMap::<String, (String, f64)>::new();
    let mut uploaders = BTreeMap::<String, (String, f64)>::new();
    let mut themes = BTreeMap::<String, (String, f64)>::new();
    let add = |group: &mut BTreeMap<String, (String, f64)>, key: String, label: &str, seconds| {
        group.entry(key).or_insert_with(|| (label.into(), 0.0)).1 += seconds;
    };
    let (mut artist_seconds, mut uploader_seconds, mut theme_seconds) = (0.0, 0.0, 0.0);
    for (track, &seconds) in tracks {
        if seconds <= 0.0 {
            continue;
        }
        let local = q
            .query_row([track], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .optional()
            .map_err(err)?;
        let fallback = names.get(track);
        let (local_artist, uid, uploader, source, title) = local.unwrap_or_else(|| {
            (
                String::new(),
                None,
                String::new(),
                String::new(),
                String::new(),
            )
        });
        let artist = if local_artist.is_empty() {
            fallback.map(|v| v.1.as_str()).unwrap_or_default()
        } else {
            &local_artist
        };
        let artist = artist.trim();
        if !artist.is_empty() && artist != uploader && artist != "未知歌手" && artist != "歌手未知"
        {
            artist_seconds += seconds;
            add(&mut artists, artist.to_lowercase(), artist, seconds);
        }
        if !uploader.trim().is_empty() {
            uploader_seconds += seconds;
            let key = uid
                .filter(|id| *id > 0)
                .map(|id| format!("id:{id}"))
                .unwrap_or_else(|| format!("name:{}", uploader.trim().to_lowercase()));
            add(&mut uploaders, key, uploader.trim(), seconds);
        }
        let bvid = track
            .strip_prefix("bilibili:")
            .and_then(|id| id.split_once(':'))
            .map(|(bvid, _)| bvid);
        if let Some(labels) = bvid
            .and_then(|bvid| tags.get(bvid))
            .filter(|labels| !labels.is_empty())
        {
            theme_seconds += seconds;
            let mut seen = std::collections::HashSet::new();
            for label in labels {
                let (key, label) = tag_key(label);
                if !key.is_empty() && seen.insert(key.clone()) {
                    add(&mut themes, key, label, seconds);
                }
            }
            continue;
        }
        let caption = if !source.is_empty() {
            source
        } else if !title.is_empty() {
            title
        } else {
            fallback.map(|v| v.0.clone()).unwrap_or_default()
        };
        let caption = caption.to_lowercase();
        // Explicit title cues only. No inferred genre from a singer's identity.
        let mut has_theme = false;
        for (label, cues) in [
            (
                "现场演出",
                &["现场版", "演唱会", "音乐节", "(live)", "live session"][..],
            ),
            (
                "翻唱",
                &["翻唱", "翻彈", "翻弹", "(cover)", "歌ってみた"][..],
            ),
            (
                "原声配乐",
                &["原声带", "原声配乐", "电影配乐", "soundtrack", "原聲帶"][..],
            ),
            (
                "古典",
                &["古典音乐", "古典音樂", "交响曲", "交響曲", "协奏曲"][..],
            ),
            ("爵士", &["爵士", "jazz"][..]),
            ("摇滚", &["摇滚", "搖滾", "rock concert"][..]),
            (
                "白噪音与环境声",
                &["白噪音", "环境音", "環境音", "ambient sound"][..],
            ),
            (
                "历史与人文",
                &["讲历史", "中国通史", "中國通史", "历史解说"][..],
            ),
        ] {
            if cues.iter().any(|cue| caption.contains(cue)) {
                has_theme = true;
                add(&mut themes, label.into(), label, seconds);
            }
        }
        if has_theme {
            theme_seconds += seconds;
        }
    }
    let rank = |group: BTreeMap<String, (String, f64)>| {
        let mut items = group.into_iter().collect::<Vec<_>>();
        items.sort_by(|a, b| b.1.1.total_cmp(&a.1.1).then(a.0.cmp(&b.0)));
        items
            .into_iter()
            .take(12)
            .map(|(id, (label, seconds))| json!({"id":id,"label":label,"seconds":seconds}))
            .collect::<Vec<_>>()
    };
    Ok(json!({
        "artists":rank(artists),"uploaders":rank(uploaders),"themes":rank(themes),
        "artistSeconds":artist_seconds,"uploaderSeconds":uploader_seconds,"themeSeconds":theme_seconds
    }))
}
#[cfg(test)]
#[test]
fn preferences_include_tracks_outside_the_top_fifty_and_keep_artist_and_uploader_separate() {
    let c = Connection::open_in_memory().unwrap();
    crate::infrastructure::migrations::migrate(&c).unwrap();
    let mut tracks = Seconds::new();
    let names = BTreeMap::new();
    for i in 0..60 {
        let id = format!("bilibili:BV1:{i}");
        let artist = if i < 50 {
            format!("歌手 {i}")
        } else {
            "累计歌手".into()
        };
        c.execute("INSERT INTO source_items(id,provider,bvid,cid,uploader_id,uploader_name,source_title) VALUES(?1,'bilibili','BV1',?2,42,'投稿人','翻唱现场版')",params![id,i]).unwrap();
        c.execute(
            "INSERT INTO tracks(id,source_item_id,title,artist) VALUES(?1,?1,'曲名',?2)",
            params![id, artist],
        )
        .unwrap();
        tracks.insert(id, if i < 50 { 10.0 } else { 8.0 });
    }
    let report = preferences(&c, &tracks, &names).unwrap();
    assert_eq!(report["artists"][0]["label"], "累计歌手");
    assert_eq!(report["artists"][0]["seconds"], 80.0);
    assert_eq!(report["uploaders"][0]["seconds"], 580.0);
    assert_eq!(report["themeSeconds"], 580.0);
    assert_eq!(report["themes"].as_array().unwrap().len(), 2);
}

#[cfg(test)]
#[test]
fn video_tags_merge_aliases_and_are_weighted_across_parts() {
    let c = Connection::open_in_memory().unwrap();
    crate::infrastructure::migrations::migrate(&c).unwrap();
    c.execute(
        "INSERT INTO sync_info VALUES(?1,?2)",
        params![
            "bili-tags:BV17J411z74y",
            json!({"tags": ["原创曲", "原创歌曲", "VOCALOID", "电子音乐"]}).to_string(),
        ],
    )
    .unwrap();
    let tracks = Seconds::from([
        ("bilibili:BV17J411z74y:1".into(), 50.0),
        ("bilibili:BV17J411z74y:2".into(), 70.0),
    ]);
    let report = preferences(&c, &tracks, &BTreeMap::new()).unwrap();
    assert_eq!(report["themeSeconds"], 120.0);
    let tags = report["themes"].as_array().unwrap();
    assert_eq!(tags.len(), 3);
    assert!(tags.iter().all(|tag| tag["seconds"] == 120.0));
    assert!(tags.iter().any(|tag| tag["label"] == "原创歌曲"));
}
pub(super) fn meta(c: &Connection, key: &str) -> Result<Option<String>, String> {
    c.query_row(
        "SELECT value FROM listening_meta WHERE key=?1",
        [key],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
}
pub(super) fn put_meta(c: &Connection, key: &str, value: &str) -> Result<(), String> {
    c.execute("INSERT INTO listening_meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,value]).map_err(err)?;
    Ok(())
}
pub(super) fn valid(b: &Bucket, uid: &str) -> bool {
    b.plays.len() <= 50000
        && b.plays
            .values()
            .chain(b.day_plays.values())
            .chain(b.daily_plays.values().flat_map(|m| m.values()))
            .all(|v| v.is_finite() && *v >= 0.0 && v.fract() == 0.0)
        && b.schema == 1
        && b.uid == uid
        && uuid::Uuid::parse_str(&b.source).is_ok()
        && (b.month == "baseline"
            || (b.month.len() == 7
                && b.month.as_bytes()[4] == b'-'
                && b.month
                    .bytes()
                    .enumerate()
                    .all(|(i, c)| i == 4 || c.is_ascii_digit())))
        && b.tracks.len() <= 50000
        && b.days.len() <= 36600
        && b.names.len() <= 50000
        && b.tracks
            .iter()
            .all(|(k, v)| k.len() <= 240 && v.is_finite() && *v >= 0.0)
        && b.days
            .iter()
            .all(|(d, v)| d.len() == 10 && v.is_finite() && *v >= 0.0)
        && b.daily.iter().all(|(d, ts)| {
            d.len() == 10 && ts.len() <= 50000 && ts.values().all(|v| v.is_finite() && *v >= 0.0)
        })
        && b.names
            .values()
            .all(|(t, a)| t.len() <= 4096 && a.len() <= 4096)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recording_migrates_once_and_pruning_preserves_totals() {
        let c = Connection::open_in_memory().unwrap();
        crate::infrastructure::migrations::migrate(&c).unwrap();
        c.execute("INSERT INTO listening_totals VALUES('song',120)", [])
            .unwrap();
        c.execute("INSERT INTO listening_days VALUES('2025-01-01',120)", [])
            .unwrap();
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        record(&c, &dir, "42", "song", 15.0, None, None).unwrap();
        record(&c, &dir, "42", "song", 15.0, None, None).unwrap();
        let v = query(&c, &dir, "42").unwrap();
        assert!((v["total"]["seconds"].as_f64().unwrap() - 150.0).abs() < 0.01);
        assert_eq!(v["total"]["tracks"], 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
    fn setup() -> (Connection, std::path::PathBuf) {
        let c = Connection::open_in_memory().unwrap();
        crate::infrastructure::migrations::migrate(&c).unwrap();
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        init(&c, &dir, "42").unwrap();
        (c, dir)
    }
    #[test]
    fn monthly_replacements_are_idempotent_and_sources_add_without_double_counting_days() {
        let (c, dir) = setup();
        let day: String = c
            .query_row("SELECT date('now','+8 hours')", [], |r| r.get(0))
            .unwrap();
        let mut b = Bucket {
            schema: 1,
            uid: "42".into(),
            source: uuid::Uuid::new_v4().to_string(),
            month: day[..7].into(),
            revision: 1,
            tracks: BTreeMap::from([("song".into(), 60.0)]),
            days: BTreeMap::from([(day.clone(), 60.0)]),
            ..Default::default()
        };
        save(&c, &b, false, false).unwrap();
        save(&c, &b, false, false).unwrap();
        assert_eq!(query(&c, &dir, "42").unwrap()["total"]["seconds"], 60.0);
        b.tracks.insert("song".into(), 90.0);
        b.days.insert(day.clone(), 90.0);
        b.revision += 1;
        save(&c, &b, false, false).unwrap();
        b.source = uuid::Uuid::new_v4().to_string();
        save(&c, &b, false, false).unwrap();
        let v = query(&c, &dir, "42").unwrap();
        assert_eq!(v["total"]["seconds"], 180.0);
        assert_eq!(v["total"]["tracks"], 1);
        assert_eq!(v["total"]["days"], 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn samples_split_at_account_midnight_and_month_boundary() {
        let (c, dir) = setup();
        let end: f64 = c
            .query_row("SELECT unixepoch('2026-10-31 16:00:05')", [], |r| r.get(0))
            .unwrap();
        record(&c, &dir, "42", "song", 15.0, Some(end), None).unwrap();
        let source = meta(&c, "source").unwrap().unwrap();
        let october = load(&c, &source, "2026-10").unwrap().unwrap();
        let november = load(&c, &source, "2026-11").unwrap().unwrap();
        assert_eq!(october.days["2026-10-31"], 10.0);
        assert_eq!(november.days["2026-11-01"], 5.0);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn valid_play_is_once_per_session_and_restore_starts_zero_contribution() {
        let (c, dir) = setup();
        for _ in 0..3 {
            record(&c, &dir, "42", "song", 15.0, None, Some("session-one")).unwrap();
        }
        assert_eq!(query(&c, &dir, "42").unwrap()["total"]["plays"], 1.0);
        record(&c, &dir, "42", "song", 30.0, None, Some("session-two")).unwrap();
        assert_eq!(query(&c, &dir, "42").unwrap()["total"]["plays"], 2.0);
        let old = meta(&c, "source").unwrap().unwrap();
        let restored = dir.join("new-installation");
        std::fs::create_dir(&restored).unwrap();
        record(&c, &restored, "42", "song", 15.0, None, None).unwrap();
        let new = meta(&c, "source").unwrap().unwrap();
        assert_ne!(old, new);
        assert!(
            (load(
                &c,
                &new,
                &c.query_row("SELECT strftime('%Y-%m','now','+8 hours')", [], |r| r
                    .get::<_, String>(0))
                    .unwrap()
            )
            .unwrap()
            .unwrap()
            .tracks["song"]
                - 15.0)
                .abs()
                < 0.01
        );
        assert!(
            (query(&c, &restored, "42").unwrap()["total"]["seconds"]
                .as_f64()
                .unwrap()
                - 90.0)
                .abs()
                < 0.01
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn detail_expiry_keeps_lifetime_song_and_day_totals() {
        let (c, dir) = setup();
        let end: f64 = c
            .query_row("SELECT unixepoch('2020-01-01 12:00:00')", [], |r| r.get(0))
            .unwrap();
        record(&c, &dir, "42", "song", 120.0, Some(end), None).unwrap();
        let v = query(&c, &dir, "42").unwrap();
        assert_eq!(v["total"]["seconds"], 120.0);
        assert_eq!(v["total"]["tracks"], 1);
        assert!(buckets(&c).unwrap().iter().all(|b| b.daily.is_empty()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
