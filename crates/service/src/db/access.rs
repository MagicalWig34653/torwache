//! Who may sign in: passkeys, their sessions and setup links. Only digests of session
//! tokens and setup codes are kept, so a copy of the database opens nothing.

use rusqlite::{OptionalExtension, TransactionBehavior, params};

use serde_json::json;

use super::{ACCESS_SECTION, Author, Db, record, signed};

/// A setup link is good for 15 minutes.
pub const SETUP_CODE_MS: u64 = 15 * 60_000;
/// A session ends after eight hours without use ...
pub const SESSION_IDLE_MS: u64 = 8 * 3_600_000;
/// ... and in any case after seven days.
pub const SESSION_MAX_MS: u64 = 7 * 24 * 3_600_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Passkey {
    /// The credential id, base64url.
    pub id: String,
    pub label: String,
    /// SEC1, uncompressed.
    pub public_key: Vec<u8>,
    pub sign_count: u32,
    pub created_ms: u64,
    pub last_used_ms: Option<u64>,
}

/// Who a session belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionOwner {
    pub passkey_id: String,
    pub label: String,
    pub expires_ms: u64,
}

/// What taking a passkey away came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    Removed,
    Missing,
    /// It is the only one.
    Last,
}

fn text(e: rusqlite::Error) -> String {
    format!("database: {e}")
}

fn unsigned(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

fn passkey_of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Passkey> {
    Ok(Passkey {
        id: row.get(0)?,
        label: row.get(1)?,
        public_key: row.get(2)?,
        sign_count: u32::try_from(row.get::<_, i64>(3)?).unwrap_or(u32::MAX),
        created_ms: unsigned(row.get(4)?),
        last_used_ms: row.get::<_, Option<i64>>(5)?.map(unsigned),
    })
}

const PASSKEY_COLUMNS: &str = "id, label, public_key, sign_count, created_ms, last_used_ms";

impl Db {
    /// Keeps the digest of a new setup code, and who made it, in one step.
    pub fn add_setup_code(
        &self,
        code_hash: &str,
        expires_ms: u64,
        author: &Author,
        now_ms: u64,
    ) -> Result<(), String> {
        let mut state = self.lock();
        let transaction = state.connection.transaction().map_err(text)?;
        transaction
            .execute(
                "INSERT INTO setup_codes (code_hash, expires_ms, made_by) VALUES (?1, ?2, ?3)",
                params![code_hash, signed(expires_ms), author.actor],
            )
            .map_err(text)?;
        let after = json!({"what": "setup_link"}).to_string();
        record(
            &transaction,
            now_ms,
            author,
            ACCESS_SECTION,
            None,
            Some(&after),
        )
        .map_err(text)?;
        transaction.commit().map_err(text)
    }

    /// Whether anybody can sign in.
    pub fn has_passkeys(&self) -> Result<bool, String> {
        self.lock()
            .connection
            .query_row("SELECT EXISTS (SELECT 1 FROM passkeys)", [], |row| {
                row.get(0)
            })
            .map_err(text)
    }

    /// Whether the code exists and has not expired; it stays valid.
    pub fn setup_code_valid(&self, code_hash: &str, now_ms: u64) -> Result<bool, String> {
        self.lock()
            .connection
            .query_row(
                "SELECT 1 FROM setup_codes WHERE code_hash = ?1 AND expires_ms > ?2",
                params![code_hash, signed(now_ms)],
                |_| Ok(()),
            )
            .optional()
            .map(|found| found.is_some())
            .map_err(text)
    }

    /// Uses up the code, adds the passkey, notes it in the history and opens its first session,
    /// all or nothing. `false` if the code was not valid (any more).
    pub fn register(
        &self,
        code_hash: &str,
        passkey: &Passkey,
        session_hash: &str,
        now_ms: u64,
    ) -> Result<bool, String> {
        let mut state = self.lock();
        let transaction = state
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(text)?;
        let made_by: Option<String> = transaction
            .query_row(
                "SELECT made_by FROM setup_codes WHERE code_hash = ?1 AND expires_ms > ?2",
                params![code_hash, signed(now_ms)],
                |row| row.get(0),
            )
            .optional()
            .map_err(text)?;
        let Some(made_by) = made_by else {
            return Ok(false);
        };
        transaction
            .execute("DELETE FROM setup_codes WHERE code_hash = ?1", [code_hash])
            .map_err(text)?;
        transaction
            .execute(
                "INSERT INTO passkeys (id, label, public_key, sign_count, created_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    passkey.id,
                    passkey.label,
                    passkey.public_key,
                    passkey.sign_count,
                    signed(now_ms)
                ],
            )
            .map_err(text)?;
        transaction
            .execute(
                "INSERT INTO sessions VALUES (?1, ?2, ?3, ?3)",
                params![session_hash, passkey.id, signed(now_ms)],
            )
            .map_err(text)?;
        let after =
            json!({"what": "passkey", "label": passkey.label, "linked_by": made_by}).to_string();
        let author = Author {
            actor: format!("passkey:{}", passkey.label),
            via: "api",
        };
        record(
            &transaction,
            now_ms,
            &author,
            ACCESS_SECTION,
            None,
            Some(&after),
        )
        .map_err(text)?;
        transaction.commit().map_err(text)?;
        Ok(true)
    }

    pub fn passkey(&self, id: &str) -> Result<Option<Passkey>, String> {
        self.lock()
            .connection
            .query_row(
                &format!("SELECT {PASSKEY_COLUMNS} FROM passkeys WHERE id = ?1"),
                [id],
                passkey_of,
            )
            .optional()
            .map_err(text)
    }

    /// Oldest first.
    pub fn passkeys(&self) -> Result<Vec<Passkey>, String> {
        let state = self.lock();
        let mut statement = state
            .connection
            .prepare(&format!(
                "SELECT {PASSKEY_COLUMNS} FROM passkeys ORDER BY created_ms, id"
            ))
            .map_err(text)?;
        let rows = statement.query_map([], passkey_of).map_err(text)?;
        rows.map(|row| row.map_err(text)).collect()
    }

    /// Takes a passkey away together with its sessions, and notes it in the history. The last
    /// one stays: without it nobody could sign in any more.
    pub fn remove_passkey(
        &self,
        id: &str,
        author: &Author,
        now_ms: u64,
    ) -> Result<Removal, String> {
        let mut state = self.lock();
        let transaction = state
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(text)?;
        let label: Option<String> = transaction
            .query_row("SELECT label FROM passkeys WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(text)?;
        let Some(label) = label else {
            return Ok(Removal::Missing);
        };
        let count: i64 = transaction
            .query_row("SELECT COUNT(*) FROM passkeys", [], |row| row.get(0))
            .map_err(text)?;
        if count <= 1 {
            return Ok(Removal::Last);
        }
        transaction
            .execute("DELETE FROM sessions WHERE passkey_id = ?1", [id])
            .map_err(text)?;
        transaction
            .execute("DELETE FROM passkeys WHERE id = ?1", [id])
            .map_err(text)?;
        let before = json!({"what": "passkey", "label": label}).to_string();
        record(
            &transaction,
            now_ms,
            author,
            ACCESS_SECTION,
            Some(&before),
            None,
        )
        .map_err(text)?;
        transaction.commit().map_err(text)?;
        Ok(Removal::Removed)
    }

    /// After a login: the new counter of the passkey and a new session, in one step. The
    /// counter must have grown (`false` if somebody else was faster, or it is a copy).
    pub fn login(
        &self,
        passkey_id: &str,
        old_count: u32,
        new_count: u32,
        session_hash: &str,
        now_ms: u64,
    ) -> Result<bool, String> {
        let mut state = self.lock();
        let transaction = state
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(text)?;
        let updated = transaction
            .execute(
                "UPDATE passkeys SET sign_count = ?3, last_used_ms = ?4
                 WHERE id = ?1 AND sign_count = ?2",
                params![passkey_id, old_count, new_count, signed(now_ms)],
            )
            .map_err(text)?;
        if updated == 0 {
            return Ok(false);
        }
        transaction
            .execute(
                "INSERT INTO sessions VALUES (?1, ?2, ?3, ?3)",
                params![session_hash, passkey_id, signed(now_ms)],
            )
            .map_err(text)?;
        transaction.commit().map_err(text)?;
        Ok(true)
    }

    /// The owner of a session, if it is still good; using it keeps it for another while.
    pub fn session(&self, hash: &str, now_ms: u64) -> Result<Option<SessionOwner>, String> {
        let state = self.lock();
        let found = state
            .connection
            .query_row(
                "SELECT s.passkey_id, k.label, s.created_ms, s.seen_ms FROM sessions s
                 JOIN passkeys k ON k.id = s.passkey_id WHERE s.token_hash = ?1",
                [hash],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        unsigned(row.get(2)?),
                        unsigned(row.get(3)?),
                    ))
                },
            )
            .optional()
            .map_err(text)?;
        let Some((passkey_id, label, created, seen)) = found else {
            return Ok(None);
        };
        let ends = (seen + SESSION_IDLE_MS).min(created + SESSION_MAX_MS);
        if now_ms >= ends {
            state
                .connection
                .execute("DELETE FROM sessions WHERE token_hash = ?1", [hash])
                .map_err(text)?;
            return Ok(None);
        }
        // one write a minute is enough to keep a session alive
        if now_ms >= seen + 60_000 {
            state
                .connection
                .execute(
                    "UPDATE sessions SET seen_ms = ?2 WHERE token_hash = ?1",
                    params![hash, signed(now_ms)],
                )
                .map_err(text)?;
        }
        let expires_ms = (now_ms.max(seen) + SESSION_IDLE_MS).min(created + SESSION_MAX_MS);
        Ok(Some(SessionOwner {
            passkey_id,
            label,
            expires_ms,
        }))
    }

    pub fn end_session(&self, hash: &str) -> Result<(), String> {
        self.lock()
            .connection
            .execute("DELETE FROM sessions WHERE token_hash = ?1", [hash])
            .map(drop)
            .map_err(text)
    }

    /// Forgets what has run out: sessions and setup codes.
    pub(super) fn forget_access(&self, now_ms: u64) -> rusqlite::Result<()> {
        let state = self.lock();
        let idle = signed(now_ms.saturating_sub(SESSION_IDLE_MS));
        let old = signed(now_ms.saturating_sub(SESSION_MAX_MS));
        state.connection.execute(
            "DELETE FROM sessions WHERE seen_ms < ?1 OR created_ms < ?2",
            params![idle, old],
        )?;
        state.connection.execute(
            "DELETE FROM setup_codes WHERE expires_ms <= ?1",
            [signed(now_ms)],
        )?;
        Ok(())
    }
}
