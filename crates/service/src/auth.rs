//! Signing in to the management with a passkey: setup links, the two ceremonies of WebAuthn
//! and sessions. The HTTP side is in `admin`. Access is for people only: MCP has no part in it,
//! and the admin token does not reach it (see `admin::Actor::person`).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::Service;
use crate::db::Author;
use crate::db::access::{
    AgentKey, CodeFor, Passkey, Person, Removal, SESSION_IDLE_MS, SETUP_CODE_MS, SessionOwner,
};
use crate::manage::Failure;
use crate::passkey::{self, Origin, b64};

/// How long a started registration or login may take.
const CEREMONY_MS: u64 = 300_000;
/// Open registrations (each needs a valid setup link) and names with failed password logins
/// at most.
const CEREMONY_MAX: usize = 1000;

const NOT_VALID: &str = "the setup link is not valid (any more), ask for a new one";
/// The same words for every way a login can fail.
const LOGIN_FAILED: &str = "the login failed";

/// The shortest password; length matters more than any rule about characters.
const PASSWORD_MIN: usize = 12;
/// Failed password logins per name within the window before it has to wait.
const ATTEMPTS_MAX: u32 = 5;
const ATTEMPTS_WINDOW_MS: u64 = 5 * 60_000;
/// Password logins that are hashed at the same time, each with 19 MiB; more have to come back.
pub(crate) const HASHES_AT_ONCE: usize = 2;
/// Prefix of the key of an assistant, so that it is recognised.
const AGENT_PREFIX: &str = "twa_";

struct Pending {
    challenge: Vec<u8>,
    user_id: Vec<u8>,
    expires_ms: u64,
}

/// Registrations that are under way, keyed by the digest of the setup code. In memory only: a
/// restart makes the person start again.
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

/// Logins that are under way are not kept: anybody can start one, so a started one must not take
/// room that others need. The challenge follows from the login id and a key of this process (a
/// restart makes the person start again). Kept are only the logins that succeeded, until they
/// expire, so that each one can be answered once.
pub(crate) struct Logins {
    key: [u8; 32],
    used: Mutex<HashMap<String, u64>>,
}

impl Default for Logins {
    fn default() -> Self {
        Self {
            key: random(),
            used: Mutex::default(),
        }
    }
}

impl Logins {
    /// A new login id (its expiry and a random part) and the challenge that belongs to it.
    fn begin(&self, now_ms: u64) -> (String, Vec<u8>) {
        let id = format!("{:016x}{}", now_ms + CEREMONY_MS, hex(&random::<16>()));
        let challenge = self.challenge(&id);
        (id, challenge)
    }

    /// An id that was not issued here has a challenge that nobody was asked to sign.
    fn challenge(&self, id: &str) -> Vec<u8> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key)
            .expect("HMAC takes a key of any length");
        mac.update(id.as_bytes());
        mac.finalize().into_bytes().to_vec()
    }

    fn expires_ms(id: &str) -> Option<u64> {
        u64::from_str_radix(id.get(..16)?, 16).ok()
    }

    /// Notes a login whose answer was right; `false`: it was answered already or is too old.
    fn finish(&self, id: &str, now_ms: u64) -> bool {
        let Some(expires_ms) = Self::expires_ms(id).filter(|e| *e > now_ms) else {
            return false;
        };
        let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        used.retain(|_, e| *e > now_ms);
        used.insert(id.into(), expires_ms).is_none()
    }
}

/// Failed password logins per name (lower case): how many since when. In memory only.
#[derive(Default)]
pub(crate) struct Attempts(HashMap<String, (u32, u64)>);

impl Attempts {
    /// Counts an attempt before its password is checked, so that attempts that arrive at once
    /// see each other; `false`: the name has to wait.
    fn begin(&mut self, name: &str, now_ms: u64) -> bool {
        self.0
            .retain(|_, (_, since)| now_ms < *since + ATTEMPTS_WINDOW_MS);
        if self.0.len() >= CEREMONY_MAX || self.0.get(name).is_some_and(|(n, _)| *n >= ATTEMPTS_MAX)
        {
            return false;
        }
        self.0.entry(name.into()).or_insert((0, now_ms)).0 += 1;
        true
    }

    /// Takes back the attempt that turned out to be right.
    fn succeeded(&mut self, name: &str) {
        if let Some((n, _)) = self.0.get_mut(name) {
            *n -= 1;
            if *n == 0 {
                self.0.remove(name);
            }
        }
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

/// `<salt>$<hash>`, Argon2id with its recommended parameters.
fn password_hash(password: &str, salt: &[u8]) -> String {
    let mut out = [0u8; 32];
    argon2::Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .expect("a password and a salt of fitting length");
    format!("{}${}", b64(salt), hex(&out))
}

fn password_matches(password: &str, stored: &str) -> bool {
    let salt = stored
        .split_once('$')
        .and_then(|(salt, _)| passkey::unb64(salt).ok());
    // digests are compared, so that the time of the comparison says nothing
    salt.is_some_and(|salt| digest(&password_hash(password, &salt)) == digest(stored))
}

fn person_name(name: &str) -> Result<String, Failure> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(Failure::Invalid(
            "a name has 1 to 40 characters and no control characters".into(),
        ));
    }
    Ok(name.into())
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
    for_whom: &CodeFor,
    now_ms: u64,
    author: &Author,
) -> Result<Value, Failure> {
    let code = b64(&random::<32>());
    let expires = now_ms + SETUP_CODE_MS;
    db.add_setup_code(&digest(&code), expires, for_whom, author, now_ms)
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
    // a new person: who lost the only passkey sets one up and removes the old entry
    let anyone = CodeFor {
        person_id: None,
        name: None,
    };
    let link = make_setup_link(&db, &origin, &anyone, now_ms, &author)
        .map_err(|f| f.message().to_string())?;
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

    /// Refuses a name somebody has or is about to get.
    fn name_free(&self, name: &str) -> Result<(), Failure> {
        if self.db.person_named(name).map_err(storage)?.is_some() {
            return Err(Failure::Invalid(format!(
                "there is a person named \"{name}\" already"
            )));
        }
        Ok(())
    }

    /// A link that works once, for 15 minutes: for one more passkey of a person, to invite a
    /// new one, or (neither) for the very first person.
    pub fn create_setup_link(
        &self,
        for_whom: CodeFor,
        now_ms: u64,
        author: &Author,
    ) -> Result<Value, Failure> {
        let origin = self.origin_or_off()?;
        let for_whom = match for_whom.name {
            Some(name) => {
                let name = person_name(&name)?;
                self.name_free(&name)?;
                CodeFor {
                    person_id: None,
                    name: Some(name),
                }
            }
            None => for_whom,
        };
        make_setup_link(&self.db, origin, &for_whom, now_ms, author)
    }

    /// The link for the very first person, made at start-up while nobody can sign in. `None`
    /// if passkeys are off or somebody can sign in already; the program writes it to its log.
    pub fn first_setup_link(&self, now_ms: u64) -> Result<Option<Value>, Failure> {
        if self.origin.is_none() || self.db.has_passkeys().map_err(storage)? {
            return Ok(None);
        }
        let author = Author {
            actor: "start-up".into(),
            via: "log",
        };
        self.create_setup_link(CodeFor::default(), now_ms, &author)
            .map(Some)
    }

    fn code(&self, code: &str, now_ms: u64) -> Result<CodeFor, Failure> {
        self.db
            .setup_code(&digest(code), now_ms)
            .map_err(storage)?
            .ok_or_else(|| Failure::Invalid(NOT_VALID.into()))
    }

    /// The first step of a registration: the options for the browser, and whom the link is
    /// for (`first`, `invite` or `passkey`).
    pub fn registration_options(&self, code: &str, now_ms: u64) -> Result<Value, Failure> {
        let origin = self.origin_or_off()?;
        let for_whom = self.code(code, now_ms)?;
        let (kind, name) = match (&for_whom.person_id, &for_whom.name) {
            (Some(id), _) => {
                let person = self.db.person(id).map_err(storage)?;
                let person = person.ok_or_else(|| Failure::Invalid(NOT_VALID.into()))?;
                ("passkey", Some(person.name))
            }
            (None, Some(name)) => ("invite", Some(name.clone())),
            // somebody can sign in already: the way back after a lost passkey
            (None, None) if self.db.has_passkeys().map_err(storage)? => ("recovery", None),
            (None, None) => ("first", None),
        };
        let existing: Vec<String> = self
            .db
            .passkeys()
            .map_err(storage)?
            .into_iter()
            .map(|k| k.id)
            .collect();
        let user_id = random::<16>().to_vec();
        let pending = Pending {
            challenge: random::<32>().to_vec(),
            user_id,
            expires_ms: now_ms + CEREMONY_MS,
        };
        let options = passkey::creation_options(
            origin,
            name.as_deref().unwrap_or("Torwache"),
            &pending.user_id,
            &pending.challenge,
            &existing,
        );
        self.ceremonies().put(digest(code), pending, now_ms)?;
        Ok(json!({"options": options, "kind": kind, "name": name}))
    }

    /// The last step: the browser's answer. The link is used up, the passkey (and the person)
    /// kept and a session opened, or nothing happens. `label` names the new person for the first
    /// link, else the passkey.
    pub fn register(
        &self,
        code: &str,
        label: &str,
        credential: &Value,
        now_ms: u64,
    ) -> Result<Opened, Failure> {
        let origin = self.origin_or_off()?;
        let mut for_whom = self.code(code, now_ms)?;
        let mut recovered = None;
        // a link for nobody in particular and a name that exists: that person gets this passkey.
        // Who holds such a link may do everything anyway (all persons have the same rights).
        if for_whom.person_id.is_none() && for_whom.name.is_none() {
            let person = self
                .db
                .person_named(&person_name(label)?)
                .map_err(storage)?;
            if let Some(person) = person {
                for_whom.person_id = Some(person.id);
                recovered = Some(person.name);
            }
        }
        let new_name = match (&for_whom.person_id, &for_whom.name) {
            (Some(_), _) => None,
            (None, Some(name)) => Some(name.clone()),
            (None, None) => Some(person_name(label)?),
        };
        if let Some(name) = &new_name {
            self.name_free(name)?;
        }
        let label = if for_whom.person_id.is_some() && recovered.is_none() {
            clean_label(Some(label))?
        } else {
            "Passkey".into()
        };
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
        let person = new_name.map(|name| Person {
            id: hex(&random::<16>()),
            name,
            created_ms: now_ms,
            password: None,
        });
        let person_id = match (&person, for_whom.person_id) {
            (Some(person), _) => person.id.clone(),
            (None, Some(id)) => id,
            (None, None) => return Err(Failure::Invalid(NOT_VALID.into())),
        };
        let token = hex(&random::<32>());
        let key = Passkey {
            id: registered.id,
            label: label.clone(),
            public_key: registered.public_key,
            sign_count: registered.sign_count,
            created_ms: now_ms,
            last_used_ms: None,
            person_id,
        };
        if !self
            .db
            .register(&hash, person.as_ref(), &key, &digest(&token), now_ms)
            .map_err(storage)?
        {
            return Err(Failure::Invalid(NOT_VALID.into()));
        }
        Ok(Opened {
            token,
            label: person.map(|p| p.name).or(recovered).unwrap_or(label),
            expires_ms: now_ms + SESSION_IDLE_MS,
        })
    }

    /// The first step of a login. No passkey is named: the device offers its own.
    pub fn login_options(&self, now_ms: u64) -> Result<Value, Failure> {
        let origin = self.origin_or_off()?;
        let (login_id, challenge) = self.logins.begin(now_ms);
        let options = passkey::request_options(origin, &challenge);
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
        let id = credential["id"].as_str().ok_or_else(denied)?;
        let key = self.db.passkey(id).map_err(storage)?.ok_or_else(denied)?;
        let count = passkey::verify_assertion(
            origin,
            &self.logins.challenge(login_id),
            credential,
            &key.public_key,
            key.sign_count,
        )
        .map_err(|_| denied())?;
        if !self.logins.finish(login_id, now_ms) {
            return Err(denied());
        }
        let token = hex(&random::<32>());
        if !self
            .db
            .login(&key, count, &digest(&token), now_ms)
            .map_err(storage)?
        {
            return Err(denied());
        }
        Ok(Opened {
            token,
            label: key.label,
            expires_ms: now_ms + SESSION_IDLE_MS,
        })
    }

    /// Name and password, only while switched on. Every failure reads the same; after a few
    /// of them the name has to wait.
    pub fn password_login(
        &self,
        name: &str,
        password: &str,
        now_ms: u64,
    ) -> Result<Opened, Failure> {
        let denied = || Failure::Denied(LOGIN_FAILED.into());
        if !self.db.password_login().map_err(storage)? {
            return Err(denied());
        }
        let key = name.trim().to_lowercase();
        let wait = || Failure::TooMany("too many attempts, wait a few minutes".into());
        // the slot first: who is turned away here has not used up an attempt
        let _slot = self.hashing.try_acquire().map_err(|_| wait())?;
        if !self.attempts().begin(&key, now_ms) {
            return Err(wait());
        }
        let person = self.db.person_named(name.trim()).map_err(storage)?;
        let stored = person.as_ref().and_then(|p| p.password.clone());
        // the same work for an unknown name, so that the time says nothing
        let matches = match &stored {
            Some(stored) => password_matches(password, stored),
            None => {
                password_hash(password, &random::<16>());
                false
            }
        };
        let (Some(person), true) = (person, matches) else {
            return Err(denied());
        };
        self.attempts().succeeded(&key);
        let token = hex(&random::<32>());
        self.db
            .password_session(&person.id, &digest(&token), now_ms)
            .map_err(storage)?;
        Ok(Opened {
            token,
            label: person.name,
            expires_ms: now_ms + SESSION_IDLE_MS,
        })
    }

    fn attempts(&self) -> std::sync::MutexGuard<'_, Attempts> {
        self.attempts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the sign-in page needs to know.
    pub fn sign_in_info(&self) -> Result<Value, Failure> {
        Ok(json!({"password_login": self.db.password_login().map_err(storage)?}))
    }

    pub fn set_password(
        &self,
        person_id: &str,
        password: &str,
        now_ms: u64,
        author: &Author,
    ) -> Result<Value, Failure> {
        if !self.db.password_login().map_err(storage)? {
            return Err(Failure::Invalid(
                "signing in with a password is switched off".into(),
            ));
        }
        if password.chars().count() < PASSWORD_MIN || password.len() > 200 {
            return Err(Failure::Invalid(format!(
                "a password has at least {PASSWORD_MIN} characters"
            )));
        }
        let hash = password_hash(password, &random::<16>());
        self.db
            .set_password(person_id, &hash, author, now_ms)
            .map_err(storage)?;
        Ok(json!({"saved": true}))
    }

    pub fn set_password_login(
        &self,
        on: bool,
        now_ms: u64,
        author: &Author,
    ) -> Result<Value, Failure> {
        self.db
            .set_password_login(on, author, now_ms)
            .map_err(storage)?;
        Ok(json!({"password_login": on}))
    }

    /// Who a session cookie belongs to; `None` if it is unknown or has run out.
    pub fn session(&self, token: &str, now_ms: u64) -> Result<Option<SessionOwner>, Failure> {
        self.db.session(&digest(token), now_ms).map_err(storage)
    }

    pub fn end_session(&self, token: &str) -> Result<(), Failure> {
        self.db.end_session(&digest(token)).map_err(storage)
    }

    pub fn has_password(&self, person_id: &str) -> Result<bool, Failure> {
        let person = self.db.person(person_id).map_err(storage)?;
        Ok(person.is_some_and(|p| p.password.is_some()))
    }

    /// Everybody who may sign in, oldest first, with their passkeys. Never the keys.
    pub fn people(&self, me: &str) -> Result<Value, Failure> {
        let passkeys = self.db.passkeys().map_err(storage)?;
        let shown: Vec<Value> = self
            .db
            .persons()
            .map_err(storage)?
            .iter()
            .map(|p| {
                let keys: Vec<Value> = passkeys
                    .iter()
                    .filter(|k| k.person_id == p.id)
                    .map(|k| {
                        json!({"id": k.id, "label": k.label, "created": k.created_ms,
                               "last_used": k.last_used_ms})
                    })
                    .collect();
                json!({"id": p.id, "name": p.name, "created": p.created_ms, "me": p.id == me,
                       "has_password": p.password.is_some(), "passkeys": keys})
            })
            .collect();
        Ok(json!({
            "people": shown,
            "password_login": self.db.password_login().map_err(storage)?,
        }))
    }

    /// Takes a passkey away with its sessions. The last one of a person stays.
    pub fn remove_passkey(&self, id: &str, author: &Author, now_ms: u64) -> Result<Value, Failure> {
        match self
            .db
            .remove_passkey(id, author, now_ms)
            .map_err(storage)?
        {
            Removal::Removed => Ok(json!({"removed": id})),
            Removal::Missing => Err(Failure::NotFound(format!("there is no passkey \"{id}\""))),
            Removal::Last => Err(Failure::Invalid(
                "this is the last passkey of this person: it stays, or they could not sign in"
                    .into(),
            )),
        }
    }

    /// Takes a person away. The last one stays.
    pub fn remove_person(&self, id: &str, author: &Author, now_ms: u64) -> Result<Value, Failure> {
        match self.db.remove_person(id, author, now_ms).map_err(storage)? {
            Removal::Removed => Ok(json!({"removed": id})),
            Removal::Missing => Err(Failure::NotFound(format!("there is no person \"{id}\""))),
            Removal::Last => Err(Failure::Invalid(
                "this is the last person: they stay, or nobody could sign in any more".into(),
            )),
        }
    }

    /// A new key for an AI assistant; it is part of this one answer and never shown again.
    pub fn create_agent_key(
        &self,
        name: &str,
        may_write: bool,
        now_ms: u64,
        author: &Author,
    ) -> Result<Value, Failure> {
        let name = person_name(name)?;
        let secret = format!("{AGENT_PREFIX}{}", b64(&random::<32>()));
        let key = AgentKey {
            id: hex(&random::<8>()),
            name,
            may_write,
            created_ms: now_ms,
            last_used_ms: None,
        };
        self.db
            .add_agent_key(&key, &digest(&secret), author, now_ms)
            .map_err(storage)?;
        Ok(json!({"id": key.id, "name": key.name, "write": may_write, "key": secret}))
    }

    pub fn agent_keys(&self) -> Result<Value, Failure> {
        let shown: Vec<Value> = self
            .db
            .agent_keys()
            .map_err(storage)?
            .iter()
            .map(|k| {
                json!({"id": k.id, "name": k.name, "write": k.may_write,
                       "created": k.created_ms, "last_used": k.last_used_ms})
            })
            .collect();
        Ok(json!({"keys": shown}))
    }

    /// The assistant a key belongs to, if there is one.
    pub fn agent(&self, secret: &str, now_ms: u64) -> Result<Option<AgentKey>, Failure> {
        if !secret.starts_with(AGENT_PREFIX) {
            return Ok(None);
        }
        self.db
            .use_agent_key(&digest(secret), now_ms)
            .map_err(storage)
    }

    pub fn remove_agent_key(
        &self,
        id: &str,
        author: &Author,
        now_ms: u64,
    ) -> Result<Value, Failure> {
        if !self
            .db
            .remove_agent_key(id, author, now_ms)
            .map_err(storage)?
        {
            return Err(Failure::NotFound(format!("there is no key \"{id}\"")));
        }
        Ok(json!({"removed": id}))
    }

    /// Who made a link and who gained or lost access, newest first.
    pub fn access_changes(&self, limit: usize) -> Result<Value, Failure> {
        let rows = self
            .db
            .changes(
                Some(crate::db::ACCESS_SECTION),
                limit,
                crate::http::now_ms(),
            )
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
