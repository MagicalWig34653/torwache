//! Signing in to the management with a passkey: setup links, the two ceremonies of WebAuthn
//! and sessions. The HTTP side is in `admin`. Access is for people only: MCP has no part in it,
//! and the admin token does not reach it (see `admin::Actor::person`).

use std::collections::HashMap;
use std::sync::PoisonError;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::Service;
use crate::db::Author;
use crate::db::access::{Passkey, Removal, SETUP_CODE_MS, SessionOwner};
use crate::manage::Failure;
use crate::passkey::{self, Origin, b64};

/// How long a started registration or login may take.
const CEREMONY_MS: u64 = 300_000;
/// Open ceremonies at most: nobody signs in a thousand times at once.
const CEREMONY_MAX: usize = 1000;

const NOT_VALID: &str = "the setup link is not valid (any more), ask for a new one";
/// The same words for every way a login can fail.
const LOGIN_FAILED: &str = "the login failed";

struct Pending {
    challenge: Vec<u8>,
    user_id: Vec<u8>,
    expires_ms: u64,
}

/// Registrations (keyed by the digest of the setup code) and logins (keyed by a random id)
/// that are under way. In memory only: a restart makes the person start again.
#[derive(Default)]
pub(crate) struct Ceremonies(HashMap<String, Pending>);

impl Ceremonies {
    fn put(&mut self, key: String, pending: Pending, now_ms: u64) -> Result<(), Failure> {
        self.0.retain(|_, p| p.expires_ms > now_ms);
        if self.0.len() >= CEREMONY_MAX {
            return Err(Failure::Invalid(
                "too many sign-ins are under way, try again in a few minutes".into(),
            ));
        }
        self.0.insert(key, pending);
        Ok(())
    }

    /// Each one can be answered once.
    fn take(&mut self, key: &str, now_ms: u64) -> Option<Pending> {
        self.0.remove(key).filter(|p| p.expires_ms > now_ms)
    }
}

/// A session that was just opened. `token` goes into the cookie and is not kept.
pub struct Opened {
    pub token: String,
    pub label: String,
    pub expires_ms: u64,
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("system randomness");
    bytes
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What is kept of a secret: its digest.
fn digest(secret: &str) -> String {
    hex(&Sha256::digest(secret.as_bytes()))
}

fn storage(message: String) -> Failure {
    Failure::Storage(message)
}

fn clean_label(label: Option<&str>) -> Result<String, Failure> {
    let label = label.map_or("", str::trim);
    if label.is_empty() {
        return Ok("Passkey".into());
    }
    if label.chars().count() > 40 || label.chars().any(char::is_control) {
        return Err(Failure::Invalid(
            "the name of a passkey has up to 40 characters and no control characters".into(),
        ));
    }
    Ok(label.into())
}

/// The link, kept as a digest next to who made it. The service and the command on the machine
/// (`recovery_link`) make links the same way.
fn make_setup_link(
    db: &crate::db::Db,
    origin: &Origin,
    now_ms: u64,
    author: &Author,
) -> Result<Value, Failure> {
    let code = b64(&random::<32>());
    let expires = now_ms + SETUP_CODE_MS;
    db.add_setup_code(&digest(&code), expires, author, now_ms)
        .map_err(storage)?;
    Ok(json!({
        "code": code,
        "url": format!("{}/setup?code={code}", origin.origin),
        "expires": expires,
    }))
}

/// The way back when the only passkey is lost: a link made on the machine of the service by
/// someone who can run a command there (`torwache recovery-link`). No token, API or MCP reaches
/// it, so an assistant cannot give itself access with it. The database must exist already.
pub fn recovery_link(
    db_path: &std::path::Path,
    origin: &str,
    now_ms: u64,
) -> Result<String, String> {
    let origin = Origin::parse(origin)
        .map_err(|e| format!("TORWACHE_ADMIN_ORIGIN is needed for a link: {e}"))?;
    if !db_path.exists() {
        return Err(format!(
            "no database at {}: the service has not started with it yet",
            db_path.display()
        ));
    }
    let db = crate::db::Db::open(db_path, 0, now_ms, || {
        Err("the database is empty".to_string())
    })?;
    let author = Author {
        actor: "operator".into(),
        via: "cli",
    };
    let link =
        make_setup_link(&db, &origin, now_ms, &author).map_err(|f| f.message().to_string())?;
    Ok(link["url"].as_str().unwrap_or_default().to_string())
}

impl Service {
    /// Turns passkey sign-in on for the page `origin` (`TORWACHE_ADMIN_ORIGIN`).
    pub fn with_admin_origin(mut self, origin: &str) -> Result<Self, String> {
        self.origin = Some(Origin::parse(origin)?);
        Ok(self)
    }

    pub fn admin_origin(&self) -> Option<&Origin> {
        self.origin.as_ref()
    }

    fn origin_or_off(&self) -> Result<&Origin, Failure> {
        self.origin.as_ref().ok_or_else(|| {
            Failure::Invalid(
                "passkeys are off: set TORWACHE_ADMIN_ORIGIN to the address of the management \
                 page"
                    .into(),
            )
        })
    }

    fn ceremonies(&self) -> std::sync::MutexGuard<'_, Ceremonies> {
        self.ceremonies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// A link for setting up one more passkey; valid for 15 minutes, once.
    pub fn create_setup_link(&self, now_ms: u64, author: &Author) -> Result<Value, Failure> {
        make_setup_link(&self.db, self.origin_or_off()?, now_ms, author)
    }

    /// The link for the very first passkey, made at start-up while nobody can sign in. `None`
    /// if passkeys are off or somebody can sign in already; the program writes it to its log.
    pub fn first_setup_link(&self, now_ms: u64) -> Result<Option<Value>, Failure> {
        if self.origin.is_none() || self.db.has_passkeys().map_err(storage)? {
            return Ok(None);
        }
        let author = Author {
            actor: "start-up".into(),
            via: "log",
        };
        self.create_setup_link(now_ms, &author).map(Some)
    }

    /// The first step of a registration: the options for the browser.
    pub fn registration_options(&self, code: &str, now_ms: u64) -> Result<Value, Failure> {
        self.registration_options_for(code, None, now_ms)
    }

    pub fn registration_options_for(
        &self,
        code: &str,
        label: Option<&str>,
        now_ms: u64,
    ) -> Result<Value, Failure> {
        let origin = self.origin_or_off()?;
        let label = clean_label(label)?;
        let hash = digest(code);
        if !self.db.setup_code_valid(&hash, now_ms).map_err(storage)? {
            return Err(Failure::Invalid(NOT_VALID.into()));
        }
        let existing: Vec<String> = self
            .db
            .passkeys()
            .map_err(storage)?
            .into_iter()
            .map(|k| k.id)
            .collect();
        let pending = Pending {
            challenge: random::<32>().to_vec(),
            user_id: random::<16>().to_vec(),
            expires_ms: now_ms + CEREMONY_MS,
        };
        let options = passkey::creation_options(
            origin,
            &label,
            &pending.user_id,
            &pending.challenge,
            &existing,
        );
        self.ceremonies().put(hash, pending, now_ms)?;
        Ok(json!({"options": options}))
    }

    /// The last step: the browser's answer. The link is used up, the passkey kept and a session
    /// opened, or nothing happens.
    pub fn register(
        &self,
        code: &str,
        label: &str,
        credential: &Value,
        now_ms: u64,
    ) -> Result<Opened, Failure> {
        let origin = self.origin_or_off()?;
        let label = clean_label(Some(label))?;
        let hash = digest(code);
        let pending = self
            .ceremonies()
            .take(&hash, now_ms)
            .ok_or_else(|| Failure::Invalid(NOT_VALID.into()))?;
        let registered = passkey::verify_registration(origin, &pending.challenge, credential)
            .map_err(|e| Failure::Invalid(format!("the passkey was not accepted: {e}")))?;
        if self.db.passkey(&registered.id).map_err(storage)?.is_some() {
            return Err(Failure::Invalid("this passkey is set up already".into()));
        }
        let token = hex(&random::<32>());
        let key = Passkey {
            id: registered.id,
            label: label.clone(),
            public_key: registered.public_key,
            sign_count: registered.sign_count,
            created_ms: now_ms,
            last_used_ms: None,
        };
        if !self
            .db
            .register(&hash, &key, &digest(&token), now_ms)
            .map_err(storage)?
        {
            return Err(Failure::Invalid(NOT_VALID.into()));
        }
        let expires_ms = now_ms + crate::db::access::SESSION_IDLE_MS;
        Ok(Opened {
            token,
            label,
            expires_ms,
        })
    }

    /// The first step of a login. No passkey is named: the device offers its own.
    pub fn login_options(&self, now_ms: u64) -> Result<Value, Failure> {
        let origin = self.origin_or_off()?;
        let login_id = hex(&random::<16>());
        let pending = Pending {
            challenge: random::<32>().to_vec(),
            user_id: Vec::new(),
            expires_ms: now_ms + CEREMONY_MS,
        };
        let options = passkey::request_options(origin, &pending.challenge);
        self.ceremonies().put(login_id.clone(), pending, now_ms)?;
        Ok(json!({"login_id": login_id, "options": options}))
    }

    /// The last step of a login. Every failure reads the same.
    pub fn login(
        &self,
        login_id: &str,
        credential: &Value,
        now_ms: u64,
    ) -> Result<Opened, Failure> {
        let origin = self.origin_or_off()?;
        let denied = || Failure::Denied(LOGIN_FAILED.into());
        let pending = self
            .ceremonies()
            .take(login_id, now_ms)
            .ok_or_else(denied)?;
        let id = credential["id"].as_str().ok_or_else(denied)?;
        let key = self.db.passkey(id).map_err(storage)?.ok_or_else(denied)?;
        let count = passkey::verify_assertion(
            origin,
            &pending.challenge,
            credential,
            &key.public_key,
            key.sign_count,
        )
        .map_err(|_| denied())?;
        let token = hex(&random::<32>());
        if !self
            .db
            .login(&key.id, key.sign_count, count, &digest(&token), now_ms)
            .map_err(storage)?
        {
            return Err(denied());
        }
        Ok(Opened {
            token,
            label: key.label,
            expires_ms: now_ms + crate::db::access::SESSION_IDLE_MS,
        })
    }

    /// Who a session cookie belongs to; `None` if it is unknown or has run out.
    pub fn session(&self, token: &str, now_ms: u64) -> Result<Option<SessionOwner>, Failure> {
        self.db.session(&digest(token), now_ms).map_err(storage)
    }

    pub fn end_session(&self, token: &str) -> Result<(), Failure> {
        self.db.end_session(&digest(token)).map_err(storage)
    }

    /// The passkeys that may sign in, oldest first. Never the keys.
    pub fn passkeys(&self) -> Result<Value, Failure> {
        let all = self.db.passkeys().map_err(storage)?;
        let shown: Vec<Value> = all
            .iter()
            .map(|k| {
                json!({"id": k.id, "label": k.label, "created": k.created_ms,
                       "last_used": k.last_used_ms})
            })
            .collect();
        Ok(json!({"passkeys": shown}))
    }

    /// Takes a passkey away with its sessions. The last one cannot go.
    pub fn remove_passkey(&self, id: &str, author: &Author, now_ms: u64) -> Result<Value, Failure> {
        match self
            .db
            .remove_passkey(id, author, now_ms)
            .map_err(storage)?
        {
            Removal::Removed => Ok(json!({"removed": id})),
            Removal::Missing => Err(Failure::NotFound(format!("there is no passkey \"{id}\""))),
            Removal::Last => Err(Failure::Invalid(
                "this is the last passkey: it stays, or nobody could sign in any more".into(),
            )),
        }
    }

    /// Who made a link and who gained or lost access, newest first.
    pub fn access_changes(&self, limit: usize) -> Result<Value, Failure> {
        let rows = self
            .db
            .changes(Some(crate::db::ACCESS_SECTION), limit)
            .map_err(storage)?;
        let shown: Vec<Value> = rows
            .iter()
            .map(|row| {
                let seen = row.after.as_ref().or(row.before.as_ref());
                json!({
                    "id": row.id,
                    "time": row.time_ms,
                    "actor": row.actor,
                    "via": row.via,
                    "action": row.action,
                    "what": seen.map(|v| v["what"].clone()),
                    "label": seen.and_then(|v| v.get("label")),
                    "linked_by": seen.and_then(|v| v.get("linked_by")),
                })
            })
            .collect();
        Ok(json!({"changes": shown}))
    }
}
