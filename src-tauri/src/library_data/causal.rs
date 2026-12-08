//! Register format used by existing library databases.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn hash(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct Dot {
    pub actor: String,
    pub seq: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct Context(pub BTreeMap<String, Vec<(u64, u64)>>);
impl Context {
    pub fn contains(&self, d: &Dot) -> bool {
        self.0
            .get(&d.actor)
            .is_some_and(|ranges| ranges.iter().any(|(a, b)| *a <= d.seq && d.seq <= *b))
    }
    pub fn insert(&mut self, d: &Dot) {
        self.0
            .entry(d.actor.clone())
            .or_default()
            .push((d.seq, d.seq));
        self.normalize();
    }
    fn normalize(&mut self) {
        for ranges in self.0.values_mut() {
            ranges.sort_unstable();
            let mut result: Vec<(u64, u64)> = vec![];
            for &(a, b) in ranges.iter() {
                if let Some(last) = result.last_mut()
                    && a <= last.1.saturating_add(1)
                {
                    last.1 = last.1.max(b);
                    continue;
                }
                result.push((a, b));
            }
            *ranges = result;
        }
    }
    pub fn union(&mut self, other: &Self) {
        for (actor, ranges) in &other.0 {
            self.0.entry(actor.clone()).or_default().extend(ranges);
        }
        self.normalize();
    }
    fn valid(&self) -> bool {
        self.0.len() <= 4096
            && self.0.iter().all(|(a, r)| {
                valid_actor(a)
                    && r.len() <= 8192
                    && r.iter().all(|(a, b)| *a > 0 && a <= b)
                    && r.windows(2).all(|w| w[0].1.saturating_add(1) < w[1].0)
            })
    }
}
fn valid_actor(a: &str) -> bool {
    uuid::Uuid::parse_str(a).is_ok()
        || a.strip_prefix("legacy:")
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    deny_unknown_fields
)]
pub enum Cell {
    Value(Value),
    Missing,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub dot: Dot,
    pub cell: Cell,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub seen: Context,
    pub values: Vec<Candidate>,
}
impl Register {
    pub fn merge(&mut self, other: &Self) -> Result<(), String> {
        if !self.valid() || !other.valid() {
            return Err("因果寄存器无效".into());
        }
        for a in &self.values {
            for b in &other.values {
                if a.dot == b.dot && a.cell != b.cell {
                    return Err("同一操作身份出现不同内容".into());
                }
            }
        }
        let mut values = self
            .values
            .iter()
            .filter(|a| other.values.contains(a) || !other.seen.contains(&a.dot))
            .cloned()
            .collect::<Vec<_>>();
        values.extend(
            other
                .values
                .iter()
                .filter(|b| self.values.contains(b) || !self.seen.contains(&b.dot))
                .cloned(),
        );
        values.sort_by(|a, b| a.dot.cmp(&b.dot));
        values.dedup();
        if values.len() > 64 {
            return Err("并发候选过多，请先处理冲突".into());
        }
        self.seen.union(&other.seen);
        self.values = values;
        Ok(())
    }
    fn valid(&self) -> bool {
        self.seen.valid()
            && self.values.len() <= 64
            && self
                .values
                .iter()
                .all(|v| v.dot.seq > 0 && self.seen.contains(&v.dot))
            && self.values.windows(2).all(|w| w[0].dot < w[1].dot)
    }
}

pub fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
