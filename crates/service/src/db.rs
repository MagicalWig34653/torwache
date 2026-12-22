//! The database of the stand-alone service: used tokens, settings per integration and the
//! numbers behind the statistics. SQLite in one file, for **one** instance.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use verification::{Count, Reason, Resolution, Store};

use crate::domains::DomainRow;

/// Version of the layout below, kept in `user_version`.
const VERSION: i64 = 1;

const LAYOUT: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value INTEGER NOT NULL);
CREATE TABLE used (id TEXT PRIMARY KEY, until_ms INTEGER NOT NULL) WITHOUT ROWID;
-- one row per integration as written; the empty name holds the defaults
CREATE TABLE sections (name TEXT PRIMARY KEY, body TEXT NOT NULL);
CREATE TABLE numbers (
    resolution TEXT NOT NULL,
    time_ms INTEGER NOT NULL,
    integration TEXT NOT NULL,
    name TEXT NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (resolution, time_ms, integration, name)
) WITHOUT ROWID;
";

struct State {
    connection: Connection,
    /// Rows in `used`, expired ones included.
    used: usize,
    max_used: usize,
    /// Challenges from before the database began are rejected: it cannot know about them.
    not_before_ms: u64,
}

#[derive(Clone)]
pub struct Db(Arc<Mutex<State>>);

/// Times and counts stay far below the limit of a signed number.
fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

impl State {
    fn forget_expired(&mut self, now_ms: u64) -> rusqlite::Result<()> {
        let forgotten = self
            .connection
            .execute("DELETE FROM used WHERE until_ms <= ?1", [signed(now_ms)])?;
        self.used -= forgotten.min(self.used);
        Ok(())
    }

    fn consume(
        &mut self,
        id: &str,
        until_ms: u64,
        now_ms: u64,
    ) -> rusqlite::Result<Result<(), Reason>> {
        let known = self
            .connection
            .query_row("SELECT 1 FROM used WHERE id = ?1", [id], |_| Ok(()))
            .optional()?;
        if known.is_some() {
            return Ok(Err(Reason::Used));
        }
        // a full list rejects instead of pushing out old entries
        if self.used >= self.max_used {
            self.forget_expired(now_ms)?;
            if self.used >= self.max_used {
                return Ok(Err(Reason::Unavailable));
            }
        }
        self.connection.execute(
            "INSERT INTO used (id, until_ms) VALUES (?1, ?2)",
            params![id, signed(until_ms)],
        )?;
        self.used += 1;
        Ok(Ok(()))
    }

    fn add(&mut self, counts: &[Count]) -> rusqlite::Result<()> {
        let transaction = self.connection.transaction()?;
        for c in counts {
            transaction.execute(
                "INSERT INTO numbers VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT DO UPDATE SET count = count + excluded.count",
                params![
                    c.resolution.key(),
                    signed(c.time_ms),
                    c.integration,
                    c.name,
                    signed(c.count)
                ],
            )?;
        }
        transaction.commit()
    }
}

impl Store for Db {
    fn consume(
        &self,
        id: &str,
        challenge_ms: u64,
        until_ms: u64,
        now_ms: u64,
    ) -> Result<(), Reason> {
        let mut state = self.lock();
        if challenge_ms < state.not_before_ms {
            return Err(Reason::BeforeStart);
        }
        state.consume(id, until_ms, now_ms).unwrap_or_else(|e| {
            eprintln!("database: {e}");
            Err(Reason::Unavailable)
        })
    }

    fn add(&self, counts: &[Count]) -> Result<(), String> {
        self.lock()
            .add(counts)
            .map_err(|e| format!("database: {e}"))
    }

    fn counts(
        &self,
        resolution: Resolution,
        from_ms: u64,
        to_ms: u64,
    ) -> Result<Vec<Count>, String> {
        let state = self.lock();
        let text = |e: rusqlite::Error| format!("database: {e}");
        let mut statement = state
            .connection
            .prepare(
                "SELECT integration, name, time_ms, count FROM numbers
                 WHERE resolution = ?1 AND time_ms >= ?2 AND time_ms < ?3",
            )
            .map_err(text)?;
        let rows = statement
            .query_map(
                params![resolution.key(), signed(from_ms), signed(to_ms)],
                |row| {
                    Ok(Count {
                        integration: row.get(0)?,
                        name: row.get(1)?,
                        resolution,
                        time_ms: u64::try_from(row.get::<_, i64>(2)?).unwrap_or_default(),
                        count: u64::try_from(row.get::<_, i64>(3)?).unwrap_or_default(),
                    })
                },
            )
            .map_err(text)?;
        rows.collect::<Result<_, _>>().map_err(text)
    }

    fn forget_counts(&self, resolution: Resolution, before_ms: u64) -> Result<(), String> {
        self.lock()
            .connection
            .execute(
                "DELETE FROM numbers WHERE resolution = ?1 AND time_ms < ?2",
                params![resolution.key(), signed(before_ms)],
            )
            .map(drop)
            .map_err(|e| format!("database: {e}"))
    }
}

/// Lays out an empty file and takes over what `initial` brings, in one step: after a failure
/// the next start tries again.
fn create(
    connection: &mut Connection,
    now_ms: u64,
    initial: impl FnOnce() -> Result<Vec<(String, Value)>, String>,
) -> Result<(), String> {
    let text = |e: rusqlite::Error| e.to_string();
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(text)?;
    transaction.execute_batch(LAYOUT).map_err(text)?;
    transaction
        .execute(
            "INSERT INTO meta VALUES ('not_before_ms', ?1)",
            [signed(now_ms)],
        )
        .map_err(text)?;
    for (name, body) in initial()? {
        transaction
            .execute(
                "INSERT INTO sections VALUES (?1, ?2)",
                params![name, body.to_string()],
            )
            .map_err(text)?;
    }
    transaction
        .pragma_update(None, "user_version", VERSION)
        .map_err(text)?;
    transaction.commit().map_err(text)
}

impl Db {
    /// Opens the database, and lays it out if the file is new. `initial` is only asked then.
    /// A file that is damaged or not a database is an error: replacing it silently would forget
    /// which tokens were used.
    pub fn open(
        path: &Path,
        max_used: usize,
        now_ms: u64,
        initial: impl FnOnce() -> Result<Vec<(String, Value)>, String>,
    ) -> Result<Self, String> {
        let fail = |e: &dyn Display| format!("database {}: {e}", path.display());
        // the file holds settings and paths of secrets: for the owner only, WAL files follow it
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| fail(&e))?;
        let mut connection = Connection::open(path).map_err(|e| fail(&e))?;
        let version: i64 = connection
            .busy_timeout(Duration::from_secs(2))
            // a token counts as used only when that is on the disk
            .and_then(|()| {
                connection.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;")
            })
            .and_then(|()| connection.query_row("PRAGMA user_version", [], |row| row.get(0)))
            .map_err(|e| fail(&e))?;
        match version {
            0 => create(&mut connection, now_ms, initial)?,
            VERSION => {}
            _ => return Err(fail(&"written by a newer version of torwache")),
        }
        // added later than the first layout: older files get it here, and older programs ignore it
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS domains (
                    name TEXT PRIMARY KEY,
                    active INTEGER NOT NULL,
                    added_ms INTEGER NOT NULL,
                    checked_ms INTEGER,
                    result TEXT NOT NULL
                );",
            )
            .map_err(|e| fail(&e))?;
        let number = |sql: &str| {
            connection
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .map(|n| u64::try_from(n).unwrap_or_default())
                .map_err(|e| fail(&e))
        };
        let not_before_ms = number("SELECT value FROM meta WHERE key = 'not_before_ms'")?;
        let used = number("SELECT count(*) FROM used")? as usize;
        Ok(Self(Arc::new(Mutex::new(State {
            connection,
            used,
            max_used,
            not_before_ms,
        }))))
    }

    /// After a panic in another thread, work continues with the data.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The settings as written, per integration; the defaults under the empty name.
    pub fn sections(&self) -> Result<BTreeMap<String, Value>, String> {
        let state = self.lock();
        let text = |e: rusqlite::Error| format!("database: {e}");
        let mut statement = state
            .connection
            .prepare("SELECT name, body FROM sections")
            .map_err(text)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(text)?;
        rows.map(|row| {
            let (name, body) = row.map_err(text)?;
            let body = serde_json::from_str(&body)
                .map_err(|e| format!("database: the settings of \"{name}\": {e}"))?;
            Ok((name, body))
        })
        .collect()
    }

    /// The entered external domains.
    pub fn domains(&self) -> Result<Vec<DomainRow>, String> {
        let state = self.lock();
        let text = |e: rusqlite::Error| format!("database: {e}");
        let mut statement = state
            .connection
            .prepare("SELECT name, active, added_ms, checked_ms, result FROM domains ORDER BY name")
            .map_err(text)?;
        let rows = statement
            .query_map([], |row| {
                let result: String = row.get(4)?;
                Ok(DomainRow {
                    name: row.get(0)?,
                    active: row.get::<_, i64>(1)? != 0,
                    added_ms: u64::try_from(row.get::<_, i64>(2)?).unwrap_or_default(),
                    checked_ms: row
                        .get::<_, Option<i64>>(3)?
                        .map(|v| u64::try_from(v).unwrap_or_default()),
                    result: serde_json::from_str(&result).unwrap_or(Value::Null),
                })
            })
            .map_err(text)?;
        rows.collect::<Result<_, _>>().map_err(text)
    }

    pub fn save_domain(&self, row: &DomainRow) -> Result<(), String> {
        self.lock()
            .connection
            .execute(
                "INSERT OR REPLACE INTO domains VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    row.name,
                    row.active,
                    signed(row.added_ms),
                    row.checked_ms.map(signed),
                    row.result.to_string()
                ],
            )
            .map(|_| ())
            .map_err(|e| format!("database: {e}"))
    }

    pub fn remove_domain(&self, name: &str) -> Result<(), String> {
        self.lock()
            .connection
            .execute("DELETE FROM domains WHERE name = ?1", [name])
            .map(|_| ())
            .map_err(|e| format!("database: {e}"))
    }

    /// Writes one section, or removes it.
    pub fn save(&self, name: &str, body: Option<&Value>) -> Result<(), String> {
        let state = self.lock();
        match body {
            Some(body) => state.connection.execute(
                "INSERT OR REPLACE INTO sections VALUES (?1, ?2)",
                params![name, body.to_string()],
            ),
            None => state
                .connection
                .execute("DELETE FROM sections WHERE name = ?1", [name]),
        }
        .map(|_| ())
        .map_err(|e| format!("database: {e}"))
    }

    /// Forgets used tokens that can no longer be valid. Old numbers go through the guard.
    pub fn prune(&self, now_ms: u64) {
        if let Err(e) = self.lock().forget_expired(now_ms) {
            eprintln!("database: {e}");
        }
    }
}
