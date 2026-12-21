//! SQLite scan cache with incremental rescan (issue #17).
//!
//! Two tables: `dirs` remembers the mtime of every scanned directory, `artifacts`
//! holds each artifact (as JSON) with the directory that produced it. On rescan the
//! walker calls [`ScanCache::is_fresh`]; when it returns true it takes
//! [`ScanCache::artifacts_in`] instead of running detection again.
//!
//! A third table, `operations`, holds the package operation history of [`crate::job`].
//! It is user data, so a schema rebuild keeps it.
//!
//! `usage_snapshots` and `clean_log` hold the usage history of [`crate::history`], also kept
//! across a rebuild.
//!
//! `global_listing` keeps the last global packages and caches listing, so the app can show it
//! at launch while a fresh listing runs.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

use crate::{Artifact, Error, Result, Scope};

/// Bump when the tables change. An older or newer database is dropped and rebuilt.
const SCHEMA_VERSION: i64 = 3;

/// Persistent store of the last scan results.
pub struct ScanCache {
    path: PathBuf,
    conn: Connection,
}

impl ScanCache {
    /// Default database location: `<app data dir>/vixist/cache.sqlite`
    /// (`VIXIST_DATA_DIR` overrides the directory).
    pub fn default_path() -> Option<PathBuf> {
        let dir = std::env::var_os("VIXIST_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs::data_local_dir().map(|d| d.join("vixist")))?;
        Some(dir.join("cache.sqlite"))
    }

    /// Open (creating if needed) the cache database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Error::IoAt {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let mut conn = Connection::open(path)?;
        // The app opens several connections at once; wait for a lock instead of failing.
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        // Switching to WAL skips the busy timeout and fails while another connection
        // switches it. WAL is only a speed-up and sticks once set, so ignore that.
        let _ = conn.execute_batch("PRAGMA journal_mode = WAL;");
        conn.execute_batch("PRAGMA synchronous = NORMAL;")?;
        // One writer at a time: two connections migrating together left half-built tables.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);")?;
        let version: Option<i64> = tx
            .query_row("SELECT version FROM schema_version", [], |r| r.get(0))
            .optional()?;
        if version != Some(SCHEMA_VERSION) {
            // The cache is derived data: rebuilding it is always safe.
            tx.execute_batch(&format!(
                "DROP TABLE IF EXISTS dirs;
                 DROP TABLE IF EXISTS artifacts;
                 CREATE TABLE dirs (path TEXT PRIMARY KEY, mtime INTEGER NOT NULL);
                 CREATE TABLE artifacts (path TEXT PRIMARY KEY, dir TEXT NOT NULL, json TEXT NOT NULL, root_mtime INTEGER);
                 CREATE INDEX artifacts_dir ON artifacts (dir);
                 DELETE FROM schema_version;
                 INSERT INTO schema_version (version) VALUES ({SCHEMA_VERSION});"
            ))?;
        }
        tx.commit()?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS operations (
                 id TEXT PRIMARY KEY,
                 manager TEXT NOT NULL,
                 started_at INTEGER NOT NULL,
                 json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS operations_started ON operations (started_at);
             CREATE TABLE IF NOT EXISTS global_listing (
                 id INTEGER PRIMARY KEY CHECK (id = 0),
                 listed_at INTEGER NOT NULL,
                 json TEXT NOT NULL
             );",
        )?;
        conn.execute_batch(crate::history::SCHEMA)?;
        Ok(Self {
            path: path.to_path_buf(),
            conn,
        })
    }

    /// Connection for other core modules (the operation history in [`crate::job`]).
    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// All artifacts from the last stored scan.
    pub fn load(&self) -> Result<Vec<Artifact>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT json FROM artifacts ORDER BY path")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|json| Ok(serde_json::from_str(&json?)?)).collect()
    }

    /// Replace what is cached under `roots` with `artifacts` (the results of scanning
    /// `roots`). Results cached for other roots are kept. Directory mtimes under
    /// `roots` are cleared too, so the next scan revisits them.
    pub fn store(&mut self, roots: &[PathBuf], artifacts: &[Artifact]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for root in roots {
            forget(&tx, root)?;
        }
        {
            let mut insert = tx.prepare_cached(
                "INSERT OR REPLACE INTO artifacts (path, dir, json, root_mtime) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for a in artifacts {
                let dir = match &a.scope {
                    Scope::Project(dir) => dir.as_path(),
                    _ => a.path.as_path(),
                };
                // Root mtime now, so the next scan can tell whether the size is still valid.
                let mtime = std::fs::symlink_metadata(&a.path)
                    .and_then(|m| m.modified())
                    .ok()
                    .map(nanos);
                insert.execute(params![
                    key(&a.path),
                    key(dir),
                    serde_json::to_string(a)?,
                    mtime
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// True when `dir` was recorded with exactly this `mtime`, so its cached
    /// artifacts are still valid and detection can be skipped.
    pub fn is_fresh(&self, dir: &Path, mtime: SystemTime) -> Result<bool> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT mtime FROM dirs WHERE path = ?1")?;
        let stored: Option<i64> = stmt.query_row([key(dir)], |r| r.get(0)).optional()?;
        Ok(stored == Some(nanos(mtime)))
    }

    /// Cached artifacts produced by scanning `dir`.
    pub fn artifacts_in(&self, dir: &Path) -> Result<Vec<Artifact>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT json FROM artifacts WHERE dir = ?1 ORDER BY path")?;
        let rows = stmt.query_map([key(dir)], |r| r.get::<_, String>(0))?;
        rows.map(|json| Ok(serde_json::from_str(&json?)?)).collect()
    }

    /// Record that `dir` was scanned at `mtime` and produced `artifacts`
    /// (replacing what was cached for it before).
    pub fn record_dir(
        &mut self,
        dir: &Path,
        mtime: SystemTime,
        artifacts: &[Artifact],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM artifacts WHERE dir = ?1", [key(dir)])?;
        tx.execute(
            "INSERT OR REPLACE INTO dirs (path, mtime) VALUES (?1, ?2)",
            params![key(dir), nanos(mtime)],
        )?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT OR REPLACE INTO artifacts (path, dir, json) VALUES (?1, ?2, ?3)",
            )?;
            for a in artifacts {
                insert.execute(params![key(&a.path), key(dir), serde_json::to_string(a)?])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Replace the stored global listing, stamped with the current time.
    /// Size and root mtime of every cached project artifact, for [`crate::scan::ScanOpts::known_sizes`].
    pub fn known_sizes(&self) -> Result<std::collections::HashMap<PathBuf, (u64, SystemTime)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT json, root_mtime FROM artifacts WHERE root_mtime IS NOT NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out = std::collections::HashMap::new();
        for row in rows {
            let (json, mtime) = row?;
            let a: Artifact = serde_json::from_str(&json)?;
            if matches!(a.scope, Scope::Project(_)) {
                let t = UNIX_EPOCH + std::time::Duration::from_nanos(mtime.max(0) as u64);
                out.insert(a.path, (a.size, t));
            }
        }
        Ok(out)
    }

    pub fn store_global(&mut self, artifacts: &[Artifact]) -> Result<()> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.conn.execute(
            "INSERT OR REPLACE INTO global_listing (id, listed_at, json) VALUES (0, ?1, ?2)",
            params![now, serde_json::to_string(artifacts)?],
        )?;
        Ok(())
    }

    /// The last stored global listing and when it was listed (unix seconds), if any.
    pub fn load_global(&self) -> Result<Option<(Vec<Artifact>, u64)>> {
        let row: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT listed_at, json FROM global_listing WHERE id = 0",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(at, json)| Ok((serde_json::from_str(&json)?, at as u64)))
            .transpose()
    }

    /// Forget `path` and everything below it (dirs and artifacts), e.g. after a clean.
    pub fn invalidate(&mut self, path: &Path) -> Result<()> {
        let tx = self.conn.transaction()?;
        forget(&tx, path)?;
        Ok(tx.commit()?)
    }
}

fn forget(tx: &rusqlite::Transaction<'_>, path: &Path) -> Result<()> {
    let exact = key(path);
    let prefix = key(&path.join(""));
    // substr instead of LIKE: paths may contain `%` or `_`.
    for sql in [
        "DELETE FROM dirs WHERE path = ?1 OR substr(path, 1, length(?2)) = ?2",
        "DELETE FROM artifacts WHERE path = ?1 OR substr(path, 1, length(?2)) = ?2
             OR dir = ?1 OR substr(dir, 1, length(?2)) = ?2",
    ] {
        tx.execute(sql, params![exact, prefix])?;
    }
    Ok(())
}

// shortcut: non-UTF-8 paths are stored lossily, they could collide; store bytes if that ever matters.
fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn nanos(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {

    #[test]
    fn known_sizes_round_trip_with_root_mtime() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("p");
        let nm = proj.join("node_modules");
        std::fs::create_dir_all(&nm).unwrap();
        let mut c = ScanCache::open(&tmp.path().join("c.sqlite")).unwrap();
        let mut a = crate::Artifact {
            provider: "npm".into(),
            name: "node_modules".into(),
            version: None,
            path: nm.clone(),
            scope: Scope::Project(proj),
            kind: crate::ArtifactKind::Dependencies,
            size: 42,
            last_used: None,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        };
        c.store(&[tmp.path().to_path_buf()], std::slice::from_ref(&a))
            .unwrap();
        let known = c.known_sizes().unwrap();
        let mtime = std::fs::symlink_metadata(&nm).unwrap().modified().unwrap();
        assert_eq!(known.get(&nm), Some(&(42, mtime)));
        // Global and cache entries are not reused by the project walker.
        a.scope = Scope::Cache;
        c.store(&[tmp.path().to_path_buf()], &[a]).unwrap();
        assert!(c.known_sizes().unwrap().is_empty());
    }
    use super::*;

    #[test]
    fn concurrent_opens_migrate_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("cache.db");
        for round in 0..5 {
            // Start from an old schema, as after an app upgrade.
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "DROP TABLE IF EXISTS schema_version;
                 CREATE TABLE schema_version (version INTEGER NOT NULL);
                 INSERT INTO schema_version VALUES (1);",
            )
            .unwrap();
            drop(c);
            let handles: Vec<_> = (0..8)
                .map(|_| {
                    let db = db.clone();
                    std::thread::spawn(move || ScanCache::open(&db).map(|_| ()))
                })
                .collect();
            for h in handles {
                h.join()
                    .unwrap()
                    .unwrap_or_else(|e| panic!("round {round}: {e}"));
            }
            let c = Connection::open(&db).unwrap();
            let n: i64 = c
                .query_row("SELECT count(*) FROM artifacts", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0);
        }
    }
    use crate::ArtifactKind;
    use std::time::Duration;

    fn art(path: &str, project: &str) -> Artifact {
        Artifact {
            provider: "npm".into(),
            name: "node_modules".into(),
            version: None,
            path: PathBuf::from(path),
            scope: Scope::Project(PathBuf::from(project)),
            kind: ArtifactKind::Dependencies,
            size: 42,
            last_used: None,
            stale: false,
            safety: Default::default(),
            safety_reason: String::new(),
        }
    }

    #[test]
    fn store_load_roundtrip_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("sub/cache.sqlite");
        let items = vec![
            art("/p/a/node_modules", "/p/a"),
            art("/p/b/node_modules", "/p/b"),
        ];
        ScanCache::open(&db).unwrap().store(&[], &items).unwrap();
        let cache = ScanCache::open(&db).unwrap();
        assert_eq!(cache.load().unwrap(), items);
        assert_eq!(cache.artifacts_in(Path::new("/p/a")).unwrap(), items[..1]);
    }

    #[test]
    fn global_listing_roundtrips_apart_from_scan_results() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("c.sqlite");
        let mut g = art("/home/.npm/_cacache", "/");
        g.scope = Scope::Cache;
        {
            let mut cache = ScanCache::open(&db).unwrap();
            assert!(cache.load_global().unwrap().is_none());
            cache
                .store(&[], &[art("/p/a/node_modules", "/p/a")])
                .unwrap();
            cache.store_global(std::slice::from_ref(&g)).unwrap();
            cache.store_global(std::slice::from_ref(&g)).unwrap();
        }
        let cache = ScanCache::open(&db).unwrap();
        let (arts, at) = cache.load_global().unwrap().unwrap();
        assert_eq!(arts, vec![g]);
        assert!(at > 1_700_000_000);
        assert_eq!(
            cache.load().unwrap(),
            vec![art("/p/a/node_modules", "/p/a")]
        );
    }

    #[test]
    fn freshness_follows_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let mut cache = ScanCache::open(&dir.path().join("c.sqlite")).unwrap();
        let t = UNIX_EPOCH + Duration::from_nanos(1_700_000_000_123_456_789);
        let d = Path::new("/p/a");
        assert!(!cache.is_fresh(d, t).unwrap());
        cache
            .record_dir(d, t, &[art("/p/a/node_modules", "/p/a")])
            .unwrap();
        assert!(cache.is_fresh(d, t).unwrap());
        // 1 µs, not 1 ns: Windows SystemTime has 100 ns resolution.
        assert!(!cache.is_fresh(d, t + Duration::from_micros(1)).unwrap());

        // Re-recording replaces the dir's artifacts.
        cache.record_dir(d, t, &[]).unwrap();
        assert!(cache.artifacts_in(d).unwrap().is_empty());
    }

    #[test]
    fn invalidate_removes_subtree_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut cache = ScanCache::open(&dir.path().join("c.sqlite")).unwrap();
        let t = UNIX_EPOCH + Duration::from_secs(5);
        // Native separators: invalidate matches the subtree by `path + MAIN_SEPARATOR`.
        let root = dir.path().join("p");
        let (a, sub, ab) = (root.join("a"), root.join("a").join("sub"), root.join("ab"));
        let nm = |d: &Path| {
            art(
                &d.join("node_modules").to_string_lossy(),
                &d.to_string_lossy(),
            )
        };
        cache.record_dir(&a, t, &[nm(&a)]).unwrap();
        cache.record_dir(&sub, t, &[]).unwrap();
        cache.record_dir(&ab, t, &[nm(&ab)]).unwrap();

        cache.invalidate(&a).unwrap();
        assert!(!cache.is_fresh(&a, t).unwrap());
        assert!(!cache.is_fresh(&sub, t).unwrap());
        assert!(cache.is_fresh(&ab, t).unwrap());
        assert_eq!(cache.load().unwrap(), vec![nm(&ab)]);
    }

    #[test]
    fn store_replaces_only_scanned_roots() {
        let dir = tempfile::tempdir().unwrap();
        let mut cache = ScanCache::open(&dir.path().join("c.sqlite")).unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        let nm = |d: &Path, n: &str| {
            let p = d.join(n);
            art(
                &p.join("node_modules").to_string_lossy(),
                &p.to_string_lossy(),
            )
        };
        cache
            .store(&[a.clone(), b.clone()], &[nm(&a, "x"), nm(&b, "y")])
            .unwrap();
        // Rescanning `a` drops a's old results and keeps b's.
        cache
            .store(std::slice::from_ref(&a), &[nm(&a, "z")])
            .unwrap();
        let mut got = cache.load().unwrap();
        got.sort_by(|x, y| x.path.cmp(&y.path));
        assert_eq!(got, vec![nm(&a, "z"), nm(&b, "y")]);
    }

    #[test]
    fn schema_mismatch_rebuilds() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("c.sqlite");
        ScanCache::open(&db)
            .unwrap()
            .store(&[], &[art("/x", "/")])
            .unwrap();
        Connection::open(&db)
            .unwrap()
            .execute("UPDATE schema_version SET version = 0", [])
            .unwrap();
        assert!(ScanCache::open(&db).unwrap().load().unwrap().is_empty());
    }

    #[test]
    fn many_fresh_checks_are_fast() {
        let dir = tempfile::tempdir().unwrap();
        let mut cache = ScanCache::open(&dir.path().join("c.sqlite")).unwrap();
        let t = UNIX_EPOCH + Duration::from_secs(5);
        let dirs: Vec<PathBuf> = (0..10_000)
            .map(|i| PathBuf::from(format!("/p/{i}")))
            .collect();
        {
            let tx = cache.conn.transaction().unwrap();
            for d in &dirs {
                tx.execute(
                    "INSERT INTO dirs (path, mtime) VALUES (?1, ?2)",
                    params![key(d), nanos(t)],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }
        let start = std::time::Instant::now();
        assert!(dirs.iter().all(|d| cache.is_fresh(d, t).unwrap()));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
