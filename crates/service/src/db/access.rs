//! Who may use the management: persons with their passkeys, sessions, setup links and the keys
//! of AI assistants. Only digests of session tokens, setup codes and assistant keys are kept,
//! so a copy of the database opens nothing.

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use serde_json::json;

use super::{ACCESS_SECTION, Author, Db, record, signed};

/// A setup link is good for 15 minutes.
pub const SETUP_CODE_MS: u64 = 15 * 60_000;
/// A session ends after eight hours without use ...
pub const SESSION_IDLE_MS: u64 = 8 * 3_600_000;
/// ... and in any case after seven days.
pub const SESSION_MAX_MS: u64 = 7 * 24 * 3_600_000;

/// The switch for signing in with name and password, off unless switched on.
const PASSWORD_LOGIN: &str = "password_login";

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
    pub person_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub created_ms: u64,
    /// Salt and hash, if a password was set.
    pub password: Option<String>,
}

/// Who a setup link is for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CodeFor {
    /// One more passkey for this person.
    pub person_id: Option<String>,
    /// A new person with this name (an invitation).
    pub name: Option<String>,
}

/// Who a session belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionOwner {
    pub person_id: String,
    pub name: String,
    pub expires_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentKey {
    pub id: String,
    pub name: String,
    pub may_write: bool,
    pub created_ms: u64,
    pub last_used_ms: Option<u64>,
}

/// What taking something away came to.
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
        person_id: row.get(6)?,
    })
}

const PASSKEY_COLUMNS: &str =
    "id, label, public_key, sign_count, created_ms, last_used_ms, person_id";

fn person_of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Person> {
    Ok(Person {
        id: row.get(0)?,
        name: row.get(1)?,
        created_ms: unsigned(row.get(2)?),
        password: row.get(3)?,
    })
}

const PERSON_COLUMNS: &str = "id, name, created_ms, password";

/// Writes an entry of the access history into the caller's transaction.
fn note(
    connection: &Connection,
    now_ms: u64,
    author: &Author,
    what: &str,
    label: &str,
    gone: bool,
) -> rusqlite::Result<()> {
    let value = json!({"what": what, "label": label}).to_string();
    let (before, after) = if gone {
        (Some(value.as_str()), None)
    } else {
        (None, Some(value.as_str()))
    };
    record(connection, now_ms, author, ACCESS_SECTION, before, after)
}

impl Db {
    /// Keeps the digest of a new setup code, and who made it, in one step.
    pub fn add_setup_code(
        &self,
        code_hash: &str,
        expires_ms: u64,
        for_whom: &CodeFor,
        author: &Author,
        now_ms: u64,
    ) -> Result<(), String> {
        let mut state = self.lock();
        let transaction = state.connection.transaction().map_err(text)?;
        transaction
            .execute(
                "INSERT INTO setup_codes (code_hash, expires_ms, person_id, name, made_by)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    code_hash,
                    signed(expires_ms),
                    for_whom.person_id,
                    for_whom.name,
                    author.actor
                ],
            )
            .map_err(text)?;
        let label = for_whom.name.as_deref().unwrap_or_default();
        note(&transaction, now_ms, author, "setup_link", label, false).map_err(text)?;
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

    /// Whom the code is for, if it exists and has not expired; it stays valid.
    pub fn setup_code(&self, code_hash: &str, now_ms: u64) -> Result<Option<CodeFor>, String> {
        self.lock()
            .connection
            .query_row(
                "SELECT person_id, name FROM setup_codes
                 WHERE code_hash = ?1 AND expires_ms > ?2",
                params![code_hash, signed(now_ms)],
                |row| {
                    Ok(CodeFor {
                        person_id: row.get(0)?,
                        name: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(text)
    }

    /// Uses up the code, adds the passkey (and the person, if `new_person` is given), notes it
    /// in the history and opens a session, all or nothing. `false` if the code was not valid
    /// (any more).
    pub fn register(
        &self,
        code_hash: &str,
        new_person: Option<&Person>,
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
        let name: String = match new_person {
            Some(person) => {
                transaction
                    .execute(
                        "INSERT INTO persons (id, name, created_ms) VALUES (?1, ?2, ?3)",
                        params![person.id, person.name, signed(now_ms)],
                    )
                    .map_err(text)?;
                person.name.clone()
            }
            None => transaction
                .query_row(
                    "SELECT name FROM persons WHERE id = ?1",
                    [&passkey.person_id],
                    |row| row.get(0),
                )
                .map_err(text)?,
        };
        transaction
            .execute(
                "INSERT INTO passkeys (id, label, public_key, sign_count, created_ms, person_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    passkey.id,
                    passkey.label,
                    passkey.public_key,
                    passkey.sign_count,
                    signed(now_ms),
                    passkey.person_id
                ],
            )
            .map_err(text)?;
        transaction
            .execute(
                "INSERT INTO sessions VALUES (?1, ?2, ?3, ?4, ?4)",
                params![session_hash, passkey.person_id, passkey.id, signed(now_ms)],
            )
            .map_err(text)?;
        let author = Author {
            actor: name.clone(),
            via: "api",
        };
        let (what, label) = if new_person.is_some() {
            ("person", &name)
        } else {
            ("passkey", &passkey.label)
        };
        let after = json!({"what": what, "label": label, "linked_by": made_by}).to_string();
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

    /// Oldest first.
    pub fn persons(&self) -> Result<Vec<Person>, String> {
        let state = self.lock();
        let mut statement = state
            .connection
            .prepare(&format!(
                "SELECT {PERSON_COLUMNS} FROM persons ORDER BY created_ms, id"
            ))
            .map_err(text)?;
        let rows = statement.query_map([], person_of).map_err(text)?;
        rows.map(|row| row.map_err(text)).collect()
    }

    pub fn person(&self, id: &str) -> Result<Option<Person>, String> {
        self.lock()
            .connection
            .query_row(
                &format!("SELECT {PERSON_COLUMNS} FROM persons WHERE id = ?1"),
                [id],
                person_of,
            )
            .optional()
            .map_err(text)
    }

    /// Regardless of capitals.
    pub fn person_named(&self, name: &str) -> Result<Option<Person>, String> {
        self.lock()
            .connection
            .query_row(
                &format!("SELECT {PERSON_COLUMNS} FROM persons WHERE name = ?1"),
                [name],
                person_of,
            )
            .optional()
            .map_err(text)
    }

    /// Takes a passkey away together with its sessions. The last one of its person stays:
    /// without it that person could not sign in any more.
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
        let found: Option<(String, String)> = transaction
            .query_row(
                "SELECT label, person_id FROM passkeys WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(text)?;
        let Some((label, person_id)) = found else {
            return Ok(Removal::Missing);
        };
        let count: i64 = transaction
            .query_row(
                "SELECT COUNT(*) FROM passkeys WHERE person_id = ?1",
                [&person_id],
                |row| row.get(0),
            )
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
        note(&transaction, now_ms, author, "passkey", &label, true).map_err(text)?;
        transaction.commit().map_err(text)?;
        Ok(Removal::Removed)
    }

    /// Takes a person away with passkeys, sessions and open links. The last one stays.
    pub fn remove_person(&self, id: &str, author: &Author, now_ms: u64) -> Result<Removal, String> {
        let mut state = self.lock();
        let transaction = state
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(text)?;
        let name: Option<String> = transaction
            .query_row("SELECT name FROM persons WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(text)?;
        let Some(name) = name else {
            return Ok(Removal::Missing);
        };
        let count: i64 = transaction
            .query_row("SELECT COUNT(*) FROM persons", [], |row| row.get(0))
            .map_err(text)?;
        if count <= 1 {
            return Ok(Removal::Last);
        }
        for sql in [
            "DELETE FROM sessions WHERE person_id = ?1",
            "DELETE FROM passkeys WHERE person_id = ?1",
            "DELETE FROM setup_codes WHERE person_id = ?1",
            "DELETE FROM persons WHERE id = ?1",
        ] {
            transaction.execute(sql, [id]).map_err(text)?;
        }
        note(&transaction, now_ms, author, "person", &name, true).map_err(text)?;
        transaction.commit().map_err(text)?;
        Ok(Removal::Removed)
    }

    /// After a login: the new counter of the passkey and a new session, in one step. The
    /// counter must have grown (`false` if somebody else was faster, or it is a copy).
    pub fn login(
        &self,
        passkey: &Passkey,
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
                params![passkey.id, passkey.sign_count, new_count, signed(now_ms)],
            )
            .map_err(text)?;
        if updated == 0 {
            return Ok(false);
        }
        transaction
            .execute(
                "INSERT INTO sessions VALUES (?1, ?2, ?3, ?4, ?4)",
                params![session_hash, passkey.person_id, passkey.id, signed(now_ms)],
            )
            .map_err(text)?;
        transaction.commit().map_err(text)?;
        Ok(true)
    }

    /// A session without a passkey (signed in with a password).
    pub fn password_session(
        &self,
        person_id: &str,
        session_hash: &str,
        now_ms: u64,
    ) -> Result<(), String> {
        self.lock()
            .connection
            .execute(
                "INSERT INTO sessions VALUES (?1, ?2, NULL, ?3, ?3)",
                params![session_hash, person_id, signed(now_ms)],
            )
            .map(drop)
            .map_err(text)
    }

    /// The owner of a session, if it is still good; using it keeps it for another while.
    pub fn session(&self, hash: &str, now_ms: u64) -> Result<Option<SessionOwner>, String> {
        let state = self.lock();
        let found = state
            .connection
            .query_row(
                "SELECT s.person_id, p.name, s.created_ms, s.seen_ms FROM sessions s
                 JOIN persons p ON p.id = s.person_id WHERE s.token_hash = ?1",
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
        let Some((person_id, name, created, seen)) = found else {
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
            person_id,
            name,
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

    pub fn password_login(&self) -> Result<bool, String> {
        self.lock()
            .connection
            .query_row(
                "SELECT value FROM options WHERE key = ?1",
                [PASSWORD_LOGIN],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map(|value| value.as_deref() == Some("on"))
            .map_err(text)
    }

    /// Switching off ends the sessions that came by password.
    pub fn set_password_login(&self, on: bool, author: &Author, now_ms: u64) -> Result<(), String> {
        let mut state = self.lock();
        let transaction = state.connection.transaction().map_err(text)?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO options VALUES (?1, ?2)",
                params![PASSWORD_LOGIN, if on { "on" } else { "off" }],
            )
            .map_err(text)?;
        if !on {
            transaction
                .execute("DELETE FROM sessions WHERE passkey_id IS NULL", [])
                .map_err(text)?;
        }
        note(&transaction, now_ms, author, "password_login", "", !on).map_err(text)?;
        transaction.commit().map_err(text)
    }

    pub fn set_password(
        &self,
        person_id: &str,
        hash: &str,
        author: &Author,
        now_ms: u64,
    ) -> Result<(), String> {
        let mut state = self.lock();
        let transaction = state.connection.transaction().map_err(text)?;
        transaction
            .execute(
                "UPDATE persons SET password = ?2 WHERE id = ?1",
                params![person_id, hash],
            )
            .map_err(text)?;
        note(
            &transaction,
            now_ms,
            author,
            "password",
            &author.actor,
            false,
        )
        .map_err(text)?;
        transaction.commit().map_err(text)
    }

    pub fn add_agent_key(
        &self,
        key: &AgentKey,
        key_hash: &str,
        author: &Author,
        now_ms: u64,
    ) -> Result<(), String> {
        let mut state = self.lock();
        let transaction = state.connection.transaction().map_err(text)?;
        transaction
            .execute(
                "INSERT INTO agent_keys (id, name, key_hash, may_write, created_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![key.id, key.name, key_hash, key.may_write, signed(now_ms)],
            )
            .map_err(text)?;
        note(&transaction, now_ms, author, "assistant", &key.name, false).map_err(text)?;
        transaction.commit().map_err(text)
    }

    /// Oldest first.
    pub fn agent_keys(&self) -> Result<Vec<AgentKey>, String> {
        let state = self.lock();
        let mut statement = state
            .connection
            .prepare(
                "SELECT id, name, may_write, created_ms, last_used_ms FROM agent_keys
                 ORDER BY created_ms, id",
            )
            .map_err(text)?;
        let rows = statement
            .query_map([], |row| {
                Ok(AgentKey {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    may_write: row.get(2)?,
                    created_ms: unsigned(row.get(3)?),
                    last_used_ms: row.get::<_, Option<i64>>(4)?.map(unsigned),
                })
            })
            .map_err(text)?;
        rows.map(|row| row.map_err(text)).collect()
    }

    /// The key with this digest, noting that it was used (once a minute is enough).
    pub fn use_agent_key(&self, key_hash: &str, now_ms: u64) -> Result<Option<AgentKey>, String> {
        let state = self.lock();
        let found = state
            .connection
            .query_row(
                "SELECT id, name, may_write, created_ms, last_used_ms FROM agent_keys
                 WHERE key_hash = ?1",
                [key_hash],
                |row| {
                    Ok(AgentKey {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        may_write: row.get(2)?,
                        created_ms: unsigned(row.get(3)?),
                        last_used_ms: row.get::<_, Option<i64>>(4)?.map(unsigned),
                    })
                },
            )
            .optional()
            .map_err(text)?;
        if let Some(key) = &found
            && key.last_used_ms.is_none_or(|used| now_ms >= used + 60_000)
        {
            state
                .connection
                .execute(
                    "UPDATE agent_keys SET last_used_ms = ?2 WHERE id = ?1",
                    params![key.id, signed(now_ms)],
                )
                .map_err(text)?;
        }
        Ok(found)
    }

    pub fn remove_agent_key(&self, id: &str, author: &Author, now_ms: u64) -> Result<bool, String> {
        let mut state = self.lock();
        let transaction = state.connection.transaction().map_err(text)?;
        let name: Option<String> = transaction
            .query_row("SELECT name FROM agent_keys WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(text)?;
        let Some(name) = name else {
            return Ok(false);
        };
        transaction
            .execute("DELETE FROM agent_keys WHERE id = ?1", [id])
            .map_err(text)?;
        note(&transaction, now_ms, author, "assistant", &name, true).map_err(text)?;
        transaction.commit().map_err(text)?;
        Ok(true)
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
