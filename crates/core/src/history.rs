//! Disk usage history (issue #61): one snapshot of the totals per hour, and a log of cleans.
//!
//! Both tables are user data, so they are created outside the schema rebuild in
//! [`ScanCache::open`] and survive it, like the operation history.

use std::collections::{BTreeMap, HashMap};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::cache::ScanCache;
use crate::{Result, Scope};

const HOUR: u64 = 3600;
const DAY: u64 = 86_400;
/// Hourly snapshots older than this are reduced to one per day.
const HOURLY_FOR: u64 = 14 * DAY;
/// Snapshots older than this are deleted.
const KEEP_FOR: u64 = 730 * DAY;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS usage_snapshots (
         taken_at INTEGER NOT NULL,
         provider TEXT NOT NULL,
         scope TEXT NOT NULL,
         bytes INTEGER NOT NULL,
         items INTEGER NOT NULL,
         PRIMARY KEY (taken_at, provider, scope)
     );
     CREATE TABLE IF NOT EXISTS clean_log (
         at INTEGER NOT NULL,
         items INTEGER NOT NULL,
         files INTEGER NOT NULL,
         freed_bytes INTEGER NOT NULL,
         permanent INTEGER NOT NULL
     );";

/// Time window of [`ScanCache::usage_history`]. JSON: `"7d"`, `"30d"`, `"90d"`, `"1y"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
    #[serde(rename = "1y")]
    Year,
}

impl Range {
    /// Length and bucket size in seconds, picked for about 170 columns.
    fn span(self) -> (u64, u64) {
        match self {
            Range::Week => (7 * DAY, HOUR),
            Range::Month => (30 * DAY, 4 * HOUR),
            Range::Quarter => (90 * DAY, 12 * HOUR),
            Range::Year => (366 * DAY, 2 * DAY),
        }
    }
}

/// Bytes per scope at one point in time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub project: u64,
    pub cache: u64,
    pub global: u64,
}

impl Totals {
    pub fn total(&self) -> u64 {
        self.project + self.cache + self.global
    }
}

/// One column of the chart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bucket {
    /// Start of the bucket, unix seconds.
    pub start: u64,
    /// The last known totals at the end of the bucket; `None` before the first snapshot.
    pub totals: Option<Totals>,
    /// False when no snapshot was taken inside this bucket and `totals` is carried forward.
    pub measured: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanEvent {
    pub at: u64,
    pub items: u64,
    pub files: u64,
    pub freed_bytes: u64,
    pub permanent: bool,
}

impl CleanEvent {
    pub fn from_report(r: &crate::clean::CleanReport, permanent: bool, at: u64) -> Self {
        Self {
            at,
            items: r.cleaned.len() as u64,
            files: r.files,
            freed_bytes: r.freed_bytes,
            permanent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub range: Range,
    /// Bucket size in seconds.
    pub step: u64,
    pub buckets: Vec<Bucket>,
    pub cleans: Vec<CleanEvent>,
}

fn scope_key(s: &Scope) -> &'static str {
    match s {
        Scope::Project(_) => "project",
        Scope::Cache => "cache",
        Scope::Global => "global",
    }
}

impl ScanCache {
    /// Store the current totals (last scan plus last global listing) as the snapshot of this
    /// hour, replacing an earlier one from the same hour, then apply retention.
    pub fn record_snapshot(&mut self, now: u64) -> Result<()> {
        let mut seen = std::collections::HashSet::new();
        let mut sums: HashMap<(String, &'static str), (u64, u64)> = HashMap::new();
        let global = self.load_global()?.map(|(a, _)| a).unwrap_or_default();
        for a in self.load()?.into_iter().chain(global) {
            if !seen.insert(a.path.clone()) {
                continue;
            }
            let e = sums.entry((a.provider, scope_key(&a.scope))).or_default();
            e.0 += a.size;
            e.1 += 1;
        }
        if sums.is_empty() {
            let any: bool = self.conn().query_row(
                "SELECT EXISTS (SELECT 1 FROM usage_snapshots)",
                [],
                |r| r.get(0),
            )?;
            if !any {
                return Ok(());
            }
            // Everything was cleaned: record the drop to zero instead of keeping the old size.
            sums.insert((String::new(), "project"), (0, 0));
        }
        let hour = (now / HOUR * HOUR) as i64;
        let tx = self.conn_mut().transaction()?;
        tx.execute("DELETE FROM usage_snapshots WHERE taken_at = ?1", [hour])?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT INTO usage_snapshots (taken_at, provider, scope, bytes, items)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for ((provider, scope), (bytes, items)) in &sums {
                insert.execute(params![hour, provider, scope, *bytes as i64, *items as i64])?;
            }
        }
        let cut = now.saturating_sub(HOURLY_FOR) as i64;
        // shortcut: days are UTC days, so the kept daily point is the last one before 00:00 UTC.
        tx.execute(
            "DELETE FROM usage_snapshots WHERE taken_at < ?1 AND taken_at NOT IN (
                 SELECT MAX(taken_at) FROM usage_snapshots WHERE taken_at < ?1
                 GROUP BY taken_at / 86400)",
            [cut],
        )?;
        let old = now.saturating_sub(KEEP_FOR) as i64;
        tx.execute("DELETE FROM usage_snapshots WHERE taken_at < ?1", [old])?;
        tx.execute("DELETE FROM clean_log WHERE at < ?1", [old])?;
        Ok(tx.commit()?)
    }

    pub fn record_clean(&self, event: &CleanEvent) -> Result<()> {
        self.conn().execute(
            "INSERT INTO clean_log (at, items, files, freed_bytes, permanent) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                event.at as i64,
                event.items as i64,
                event.files as i64,
                event.freed_bytes as i64,
                event.permanent
            ],
        )?;
        Ok(())
    }

    /// Usage in `range` up to `now`, one bucket per column, plus the cleans in that window.
    pub fn usage_history(&self, range: Range, now: u64) -> Result<History> {
        let (len, step) = range.span();
        let end = (now / step + 1) * step;
        let start = end.saturating_sub(len);

        let mut points: BTreeMap<u64, Totals> = BTreeMap::new();
        let mut stmt = self.conn().prepare_cached(
            "SELECT taken_at, scope, SUM(bytes) FROM usage_snapshots
             WHERE taken_at < ?1 GROUP BY taken_at, scope",
        )?;
        let rows = stmt.query_map([end as i64], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (at, scope, bytes) = row?;
            let t = points.entry(at.max(0) as u64).or_default();
            let bytes = bytes.max(0) as u64;
            match scope.as_str() {
                "project" => t.project = bytes,
                "cache" => t.cache = bytes,
                _ => t.global = bytes,
            }
        }

        let buckets = (start..end)
            .step_by(step as usize)
            .map(|b| {
                let last = points.range(..b + step).next_back();
                Bucket {
                    start: b,
                    totals: last.map(|(_, t)| *t),
                    measured: last.is_some_and(|(at, _)| *at >= b),
                }
            })
            .collect();

        let mut stmt = self.conn().prepare_cached(
            "SELECT at, items, files, freed_bytes, permanent FROM clean_log
             WHERE at >= ?1 AND at < ?2 ORDER BY at",
        )?;
        let cleans = stmt
            .query_map([start as i64, end as i64], |r| {
                Ok(CleanEvent {
                    at: r.get::<_, i64>(0)?.max(0) as u64,
                    items: r.get::<_, i64>(1)?.max(0) as u64,
                    files: r.get::<_, i64>(2)?.max(0) as u64,
                    freed_bytes: r.get::<_, i64>(3)?.max(0) as u64,
                    permanent: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        Ok(History {
            range,
            step,
            buckets,
            cleans,
        })
    }
}

/// Current time in unix seconds.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Artifact, ArtifactKind};
    use std::path::PathBuf;

    fn art(path: &str, scope: Scope, size: u64) -> Artifact {
        Artifact {
            provider: "npm".into(),
            name: path.into(),
            version: None,
            path: PathBuf::from(path),
            scope,
            kind: ArtifactKind::Cache,
            size,
            last_used: None,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        }
    }

    fn cache_with(project: u64, cache: u64) -> (tempfile::TempDir, ScanCache) {
        let dir = tempfile::tempdir().unwrap();
        let mut c = ScanCache::open(&dir.path().join("c.sqlite")).unwrap();
        let p = art("/p/node_modules", Scope::Project("/p".into()), project);
        c.store(&[PathBuf::from("/p")], &[p]).unwrap();
        c.store_global(&[art("/npm/_cacache", Scope::Cache, cache)])
            .unwrap();
        (dir, c)
    }

    fn rows(c: &ScanCache) -> Vec<i64> {
        let mut s = c
            .conn()
            .prepare("SELECT DISTINCT taken_at FROM usage_snapshots ORDER BY taken_at")
            .unwrap();
        s.query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    const T0: u64 = 1_800_000_000 / DAY * DAY;

    #[test]
    fn same_hour_replaces_and_totals_match_cache() {
        let (_d, mut c) = cache_with(100, 40);
        c.record_snapshot(T0 + 60).unwrap();
        c.store_global(&[art("/npm/_cacache", Scope::Cache, 10)])
            .unwrap();
        c.record_snapshot(T0 + 1800).unwrap();
        assert_eq!(rows(&c), [T0 as i64]);
        let h = c.usage_history(Range::Week, T0 + 1800).unwrap();
        let last = h.buckets.last().unwrap();
        assert_eq!(
            last.totals,
            Some(Totals {
                project: 100,
                cache: 10,
                global: 0
            })
        );
        assert!(last.measured);
        assert_eq!(h.buckets.len(), 168);
    }

    #[test]
    fn gaps_carry_forward_and_start_empty() {
        let (_d, mut c) = cache_with(100, 0);
        c.record_snapshot(T0).unwrap();
        let h = c.usage_history(Range::Week, T0 + 5 * HOUR).unwrap();
        let n = h.buckets.len();
        assert!(h.buckets[..n - 6].iter().all(|b| b.totals.is_none()));
        assert!(h.buckets[n - 6].measured);
        assert!(h.buckets[n - 5..]
            .iter()
            .all(|b| !b.measured && b.totals.unwrap().project == 100));
    }

    #[test]
    fn old_hours_reduce_to_one_per_day() {
        let (_d, mut c) = cache_with(1, 0);
        for h in [1, 5, 23] {
            c.record_snapshot(T0 + h * HOUR).unwrap();
        }
        c.record_snapshot(T0 + DAY + HOUR).unwrap();
        assert_eq!(rows(&c).len(), 4);
        c.record_snapshot(T0 + 20 * DAY).unwrap();
        assert_eq!(
            rows(&c),
            [
                (T0 + 23 * HOUR) as i64,
                (T0 + DAY + HOUR) as i64,
                (T0 + 20 * DAY) as i64
            ]
        );
        c.record_snapshot(T0 + 800 * DAY).unwrap();
        assert_eq!(rows(&c), [(T0 + 800 * DAY) as i64]);
    }

    #[test]
    fn cleans_in_range_are_returned() {
        let (_d, c) = cache_with(1, 0);
        let ev = |at| CleanEvent {
            at,
            items: 2,
            files: 10,
            freed_bytes: 500,
            permanent: false,
        };
        c.record_clean(&ev(T0 - 40 * DAY)).unwrap();
        c.record_clean(&ev(T0 - DAY)).unwrap();
        let h = c.usage_history(Range::Month, T0).unwrap();
        assert_eq!(h.cleans, [ev(T0 - DAY)]);
    }

    #[test]
    fn cleaning_everything_records_zero() {
        let (_d, mut c) = cache_with(100, 0);
        c.record_snapshot(T0).unwrap();
        c.invalidate(std::path::Path::new("/p")).unwrap();
        c.store_global(&[]).unwrap();
        c.record_snapshot(T0 + 60).unwrap();
        let h = c.usage_history(Range::Week, T0 + 60).unwrap();
        assert_eq!(h.buckets.last().unwrap().totals.unwrap().total(), 0);
    }

    #[test]
    fn empty_cache_records_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = ScanCache::open(&dir.path().join("c.sqlite")).unwrap();
        c.record_snapshot(T0).unwrap();
        assert!(rows(&c).is_empty());
    }

    #[test]
    fn history_survives_a_schema_rebuild() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("c.sqlite");
        {
            let mut c = ScanCache::open(&db).unwrap();
            c.store_global(&[art("/npm/_cacache", Scope::Cache, 7)])
                .unwrap();
            c.record_snapshot(T0).unwrap();
            c.conn()
                .execute("UPDATE schema_version SET version = 1", [])
                .unwrap();
        }
        let c = ScanCache::open(&db).unwrap();
        assert_eq!(rows(&c), [T0 as i64]);
    }
}
