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
use verification::{Count, Reason, RejectedCount, RejectionStep, Resolution, Store};

use crate::domains::DomainRow;

pub mod access;

/// Version of the layout below, kept in `user_version`.
const VERSION: i64 = 5;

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

/// What version 2 added to version 1: the history of changes. `name` is the section, empty for
/// the defaults; `before` and `after` are the section as written, `NULL` where there was none.
const HISTORY: &str = "
CREATE TABLE changes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    time_ms INTEGER NOT NULL,
    actor TEXT NOT NULL,
    via TEXT NOT NULL,
    name TEXT NOT NULL,
    action TEXT NOT NULL,
    before TEXT,
    after TEXT
);
CREATE INDEX changes_by_name ON changes (name, id);
";

/// What version 3 added: who may sign in (see `access`). `sessions` and `setup_codes` keep
/// digests, never the secrets themselves. Version 4 added `made_by` to the setup codes (see
/// `ACCESS_MADE_BY`).
const ACCESS: &str = "
CREATE TABLE passkeys (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    public_key BLOB NOT NULL,
    sign_count INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    last_used_ms INTEGER
) WITHOUT ROWID;
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    passkey_id TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    seen_ms INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE setup_codes (
    code_hash TEXT PRIMARY KEY,
    expires_ms INTEGER NOT NULL,
    made_by TEXT NOT NULL DEFAULT ''
) WITHOUT ROWID;
";

/// What version 5 added: persons (a passkey belongs to one), sessions by password, the keys of
/// AI assistants, switches and the secrets of integrations (encrypted, see `secrets`).
const PEOPLE: &str = "
CREATE TABLE persons (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password TEXT,
    created_ms INTEGER NOT NULL
) WITHOUT ROWID;
ALTER TABLE passkeys ADD COLUMN person_id TEXT NOT NULL DEFAULT '';
-- every passkey so far was a person of its own, named like it
INSERT INTO persons (id, name, created_ms)
    SELECT id,
           CASE WHEN (SELECT count(*) FROM passkeys o WHERE lower(o.label) = lower(p.label)) > 1
                THEN p.label || ' ' || substr(p.id, 1, 4) ELSE p.label END,
           created_ms
    FROM passkeys p;
UPDATE passkeys SET person_id = id;
DROP TABLE sessions;
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    person_id TEXT NOT NULL,
    passkey_id TEXT,
    created_ms INTEGER NOT NULL,
    seen_ms INTEGER NOT NULL
) WITHOUT ROWID;
DROP TABLE setup_codes;
CREATE TABLE setup_codes (
    code_hash TEXT PRIMARY KEY,
    expires_ms INTEGER NOT NULL,
    person_id TEXT,
    name TEXT,
    made_by TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE options (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE secrets (name TEXT PRIMARY KEY, sealed BLOB NOT NULL) WITHOUT ROWID;
CREATE TABLE agent_keys (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    may_write INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    last_used_ms INTEGER
) WITHOUT ROWID;
";

/// What happens to the stored secret of a section when it is saved.
pub enum SecretChange {
    Keep,
    Set(Vec<u8>),
    Remove,
}
/// From layout 3: who made a setup link is kept with it, for the history of the passkey.
const ACCESS_MADE_BY: &str = "ALTER TABLE setup_codes ADD COLUMN made_by TEXT NOT NULL DEFAULT '';";

/// The name under which changes of who may sign in are kept in `changes`: no integration can
/// have it, and the history of the settings never shows it.
pub const ACCESS_SECTION: &str = "@access";

/// How long changes are kept: as long as the numbers by day, 13 months. A deleted integration is
/// shown that long.
pub const HISTORY_KEPT_MS: u64 = 396 * 24 * 3_600_000;

/// The table `gone`: integrations deleted after `since` (an SQL parameter). Their numbers by day
/// and their changes stay as they were on that day, for as long as they are shown: of what is
/// older than 13 months, everything later than `kept_from` is kept.
fn gone(since: &str) -> String {
    format!(
        "WITH gone AS (
             SELECT id, name, time_ms, before, time_ms - {HISTORY_KEPT_MS} AS kept_from FROM changes
             WHERE id IN (SELECT max(id) FROM changes GROUP BY name)
               AND action = 'remove' AND time_ms > {since}
               AND name NOT IN ('', '{ACCESS_SECTION}')
         )"
    )
}

/// Who changed something: `actor` is a person or tool, `via` the way it came in.
#[derive(Debug, Clone)]
pub struct Author {
    pub actor: String,
    /// `api`, `mcp`, `import` or `log` (the first setup link at start-up).
    pub via: &'static str,
}

/// One entry of the history, newest first when listed.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeRow {
    pub id: u64,
    pub time_ms: u64,
    pub actor: String,
    pub via: String,
    /// The section; empty for the defaults.
    pub name: String,
    /// `create`, `change` or `remove`.
    pub action: &'static str,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

/// Writes one entry; the caller holds the transaction of the change itself.
fn record(
    connection: &Connection,
    now_ms: u64,
    author: &Author,
    name: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> rusqlite::Result<()> {
    let action = match (before, after) {
        (None, _) => "create",
        (Some(_), None) => "remove",
        _ => "change",
    };
    connection
        .execute(
            "INSERT INTO changes (time_ms, actor, via, name, action, before, after)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                signed(now_ms),
                author.actor,
                author.via,
                name,
                action,
                before,
                after
            ],
        )
        .map(drop)
}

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

    fn add_rejections(&mut self, rows: &[RejectedCount]) -> rusqlite::Result<()> {
        let transaction = self.connection.transaction()?;
        for r in rows {
            transaction.execute(
                "INSERT INTO rejections VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT DO UPDATE SET count = count + excluded.count",
                params![
                    signed(r.day),
                    r.integration,
                    r.hostname,
                    r.form,
                    r.step.key(),
                    r.reason,
                    signed(r.count)
                ],
            )?;
        }
        transaction.commit()
    }

    fn rejections(&self, from_ms: u64, to_ms: u64) -> rusqlite::Result<Vec<RejectedCount>> {
        let mut statement = self.connection.prepare(
            "SELECT day_ms, integration, hostname, form, step, reason, count FROM rejections
             WHERE day_ms >= ?1 AND day_ms < ?2",
        )?;
        let number = |n: i64| u64::try_from(n).unwrap_or_default();
        let rows = statement.query_map(params![signed(from_ms), signed(to_ms)], |row| {
            Ok(RejectedCount {
                day: number(row.get(0)?),
                integration: row.get(1)?,
                hostname: row.get(2)?,
                form: row.get(3)?,
                step: RejectionStep::from_key(&row.get::<_, String>(4)?)
                    .unwrap_or(RejectionStep::Check),
                reason: row.get(5)?,
                count: number(row.get(6)?),
            })
        })?;
        rows.collect()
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
        // for the numbers by day, `before_ms` is also how far back a deletion still counts
        let sql = format!(
            "{} DELETE FROM numbers WHERE resolution = ?1 AND time_ms < ?2
             AND NOT (resolution = 'day' AND EXISTS (SELECT 1 FROM gone
                 WHERE gone.name = numbers.integration AND numbers.time_ms > gone.kept_from))",
            gone("?2")
        );
        self.lock()
            .connection
            .execute(&sql, params![resolution.key(), signed(before_ms)])
            .map(drop)
            .map_err(|e| format!("database: {e}"))
    }

    fn add_rejections(&self, rows: &[RejectedCount]) -> Result<(), String> {
        self.lock()
            .add_rejections(rows)
            .map_err(|e| format!("database: {e}"))
    }

    fn rejections(&self, from_ms: u64, to_ms: u64) -> Result<Vec<RejectedCount>, String> {
        self.lock()
            .rejections(from_ms, to_ms)
            .map_err(|e| format!("database: {e}"))
    }

    fn forget_rejections(&self, before_ms: u64) -> Result<(), String> {
        // like the numbers by day: a deleted integration keeps them as long as it is shown
        let sql = format!(
            "{} DELETE FROM rejections WHERE day_ms < ?1 AND NOT EXISTS (SELECT 1 FROM gone
                 WHERE gone.name = rejections.integration AND rejections.day_ms > gone.kept_from)",
            gone("?1")
        );
        self.lock()
            .connection
            .execute(&sql, [signed(before_ms)])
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
    transaction.execute_batch(HISTORY).map_err(text)?;
    transaction.execute_batch(ACCESS).map_err(text)?;
    transaction.execute_batch(PEOPLE).map_err(text)?;
    transaction
        .execute(
            "INSERT INTO meta VALUES ('not_before_ms', ?1)",
            [signed(now_ms)],
        )
        .map_err(text)?;
    let author = Author {
        actor: "import".into(),
        via: "import",
    };
    for (name, body) in initial()? {
        let body = body.to_string();
        transaction
            .execute("INSERT INTO sections VALUES (?1, ?2)", params![name, body])
            .map_err(text)?;
        record(&transaction, now_ms, &author, &name, None, Some(&body)).map_err(text)?;
    }
    transaction
        .pragma_update(None, "user_version", VERSION)
        .map_err(text)?;
    transaction.commit().map_err(text)
}

/// From an older layout: what was added since starts empty, nothing else changes.
fn upgrade(connection: &mut Connection, from: i64) -> rusqlite::Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if from < 2 {
        transaction.execute_batch(HISTORY)?;
    }
    if from < 3 {
        transaction.execute_batch(ACCESS)?;
    } else if from < 4 {
        transaction.execute_batch(ACCESS_MADE_BY)?;
    }
    if from < 5 {
        transaction.execute_batch(PEOPLE)?;
    }
    transaction.pragma_update(None, "user_version", VERSION)?;
    transaction.commit()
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
            1..VERSION => upgrade(&mut connection, version).map_err(|e| fail(&e))?,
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
                );
                -- rejections by website and form; added later too
                CREATE TABLE IF NOT EXISTS rejections (
                    day_ms INTEGER NOT NULL,
                    integration TEXT NOT NULL,
                    hostname TEXT NOT NULL,
                    form TEXT NOT NULL,
                    step TEXT NOT NULL,
                    reason TEXT NOT NULL,
                    count INTEGER NOT NULL,
                    PRIMARY KEY (day_ms, integration, hostname, form, step, reason)
                ) WITHOUT ROWID;
                -- the rate never refuses, so its upper threshold got a new name; the history
                -- keeps what was written at the time
                UPDATE sections SET body = json_remove(
                    json_set(body, '$.rate.slow_at', json_extract(body, '$.rate.reject_at')),
                    '$.rate.reject_at')
                WHERE json_type(body, '$.rate.reject_at') IS NOT NULL;",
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

    /// Writes one section, or removes it, and the entry of the history in the same step.
    pub fn save(
        &self,
        name: &str,
        body: Option<&Value>,
        secret: &SecretChange,
        author: &Author,
        now_ms: u64,
    ) -> Result<(), String> {
        let text = |e: rusqlite::Error| format!("database: {e}");
        let mut state = self.lock();
        let transaction = state
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(text)?;
        let before: Option<String> = transaction
            .query_row("SELECT body FROM sections WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .optional()
            .map_err(text)?;
        let after = body.map(Value::to_string);
        match &after {
            Some(after) => transaction.execute(
                "INSERT OR REPLACE INTO sections VALUES (?1, ?2)",
                params![name, after],
            ),
            None => transaction.execute("DELETE FROM sections WHERE name = ?1", [name]),
        }
        .map_err(text)?;
        match secret {
            SecretChange::Keep => Ok(0),
            SecretChange::Set(sealed) => transaction.execute(
                "INSERT OR REPLACE INTO secrets VALUES (?1, ?2)",
                params![name, sealed],
            ),
            SecretChange::Remove => {
                transaction.execute("DELETE FROM secrets WHERE name = ?1", [name])
            }
        }
        .map_err(text)?;
        record(
            &transaction,
            now_ms,
            author,
            name,
            before.as_deref(),
            after.as_deref(),
        )
        .map_err(text)?;
        transaction.commit().map_err(text)
    }

    /// The encrypted secrets the service made, by integration.
    pub fn secrets(&self) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let state = self.lock();
        let text = |e: rusqlite::Error| format!("database: {e}");
        let mut statement = state
            .connection
            .prepare("SELECT name, sealed FROM secrets")
            .map_err(text)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(text)?;
        rows.collect::<Result<_, _>>().map_err(text)
    }

    /// The integrations whose last change was their removal, not longer ago than the history is
    /// kept: name, when, and the settings it had. Newest first.
    pub fn removed(&self, now_ms: u64) -> Result<Vec<(String, u64, Value)>, String> {
        let text = |e: rusqlite::Error| format!("database: {e}");
        let state = self.lock();
        let mut statement = state
            .connection
            .prepare(&format!(
                "{} SELECT name, time_ms, before FROM gone ORDER BY time_ms DESC, id DESC",
                gone("?1")
            ))
            .map_err(text)?;
        let since = signed(now_ms.saturating_sub(HISTORY_KEPT_MS));
        let rows = statement
            .query_map([since], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(text)?;
        rows.map(|row| {
            let (name, time_ms, before) = row.map_err(text)?;
            let before = before
                .and_then(|b| serde_json::from_str(&b).ok())
                .unwrap_or(Value::Null);
            Ok((name, u64::try_from(time_ms).unwrap_or_default(), before))
        })
        .collect()
    }

    /// The history of the settings, newest first; of one section if `name` is given (empty: the
    /// defaults). Changes of who may sign in are only kept for `ACCESS_SECTION`. Nothing older
    /// than 13 months is told, cleared away or not, except of a deleted integration (`gone`).
    pub fn changes(
        &self,
        name: Option<&str>,
        limit: usize,
        now_ms: u64,
    ) -> Result<Vec<ChangeRow>, String> {
        let text = |e: rusqlite::Error| format!("database: {e}");
        let state = self.lock();
        let mut statement = state
            .connection
            .prepare(&format!(
                "{} SELECT id, time_ms, actor, via, name, action, before, after FROM changes
                 WHERE ((?1 IS NULL AND name != ?3) OR name = ?1)
                   AND (time_ms > ?4 OR EXISTS (SELECT 1 FROM gone
                        WHERE gone.name = changes.name AND changes.time_ms > gone.kept_from))
                 ORDER BY id DESC LIMIT ?2",
                gone("?4")
            ))
            .map_err(text)?;
        let since = signed(now_ms.saturating_sub(HISTORY_KEPT_MS));
        let rows = statement
            .query_map(params![name, limit as i64, ACCESS_SECTION, since], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                ))
            })
            .map_err(text)?;
        let section = |body: Option<String>| {
            body.map(|b| serde_json::from_str(&b).map_err(|e| format!("database: history: {e}")))
                .transpose()
        };
        rows.map(|row| {
            let (id, time_ms, actor, via, name, action, before, after) = row.map_err(text)?;
            Ok(ChangeRow {
                id: u64::try_from(id).unwrap_or_default(),
                time_ms: u64::try_from(time_ms).unwrap_or_default(),
                actor,
                via,
                name,
                action: match action.as_str() {
                    "create" => "create",
                    "remove" => "remove",
                    _ => "change",
                },
                before: section(before)?,
                after: section(after)?,
            })
        })
        .collect()
    }

    /// Forgets used tokens that can no longer be valid. Old numbers go through the guard.
    pub fn prune(&self, now_ms: u64) {
        let mut state = self.lock();
        if let Err(e) = state.forget_expired(now_ms) {
            eprintln!("database: {e}");
        }
        drop(state);
        if let Err(e) = self.forget_access(now_ms) {
            eprintln!("database: {e}");
        }
        let state = self.lock();
        let before = signed(now_ms.saturating_sub(HISTORY_KEPT_MS));
        if let Err(e) = state.connection.execute(
            &format!(
                "{} DELETE FROM changes WHERE time_ms < ?1 AND NOT EXISTS (SELECT 1 FROM gone
                         WHERE gone.name = changes.name AND changes.time_ms > gone.kept_from)",
                gone("?1")
            ),
            [before],
        ) {
            eprintln!("database: {e}");
        }
    }
}
