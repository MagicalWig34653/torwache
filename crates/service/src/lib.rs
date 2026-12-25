//! The stand-alone service without HTTP: signing key, database, secrets and the stored IP lists
//! around the core (`verification::Guard`). The caller supplies the clock.

pub mod admin;
pub mod auth;
pub mod db;
pub mod dns;
pub mod domains;
pub mod http;
pub mod ip_lists;
pub mod manage;
mod mcp;
pub mod passkey;
pub mod secrets;
pub mod web;

use std::collections::BTreeMap;
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;
use tokio::sync::Semaphore;
use verification::settings::{self, ConfigFile, Integration, IpList};
use verification::{Guard, HOUR_MS, SECRET_MIN, Settings, SigningKey};

use db::Db;

pub use verification::{Issued, ListStatus, Rejection, Request};

/// The used list is at most this long; when it is full, nothing old is pushed out.
const USED_MAX: usize = 100_000;

pub struct Paths {
    /// Configuration file, taken over once into a new database.
    pub config: PathBuf,
    pub key: PathBuf,
    pub db: PathBuf,
    /// Directory for the fetched IP lists.
    pub lists: PathBuf,
}

/// Why a file or address does not work, in plain words.
pub fn system_error(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "it does not exist".into(),
        io::ErrorKind::PermissionDenied => "permission denied".into(),
        io::ErrorKind::IsADirectory => "it is a directory".into(),
        io::ErrorKind::AddrInUse => "the address is already in use".into(),
        io::ErrorKind::AddrNotAvailable => "this machine does not have that address".into(),
        io::ErrorKind::InvalidInput => "not a valid address (example: 127.0.0.1:8080)".into(),
        _ => format!("operating system error ({e})"),
    }
}

/// The secrets the service made itself: encrypted rows and the key that opens them.
struct Stored<'a> {
    sealer: &'a secrets::Sealer,
    rows: &'a BTreeMap<String, Vec<u8>>,
}

/// The secret of an integration: from the file the operator keeps it in, or the stored one.
fn read_secret(name: &str, integration: &Integration, stored: &Stored) -> Result<Vec<u8>, String> {
    let Some(path) = &integration.secret_file else {
        let Some(sealed) = stored.rows.get(name) else {
            return Err("secret_file is missing".into());
        };
        return stored.sealer.open(name, sealed).ok_or_else(|| {
            "the stored secret cannot be read any more (the signing key was changed), renew it"
                .into()
        });
    };
    let place = path.display();
    let unreadable =
        |e: io::Error| format!("secret_file {place} is not readable: {}", system_error(&e));
    let kind = std::fs::metadata(path).map_err(unreadable)?;
    // a device or a pipe would never end
    if !kind.is_file() {
        return Err(format!("secret_file {place} is not a file"));
    }
    let content = std::fs::read(path).map_err(unreadable)?;
    if content.trim_ascii_end().len() < SECRET_MIN {
        return Err(format!(
            "secret_file {place}: the secret has fewer than {SECRET_MIN} characters"
        ));
    }
    Ok(content)
}

/// Per integration: why its secret cannot be used.
/// What keeps an integration from working as written: a secret the host cannot read, and a stored
/// host or sitekey of the wrong form (each by integration name, with the text for the operator).
#[derive(Default)]
pub(crate) struct Problems {
    secret: BTreeMap<String, String>,
    value: BTreeMap<String, String>,
}

impl Problems {
    /// The faults for `Guard::health` and `Integration::state`.
    fn faults(&self, name: &str) -> (bool, bool) {
        (
            self.secret.contains_key(name),
            self.value.contains_key(name),
        )
    }

    /// The text shown as `problem`: the secret first, as it wins in the state too.
    fn text(&self, name: &str) -> Option<&str> {
        self.secret
            .get(name)
            .or_else(|| self.value.get(name))
            .map(String::as_str)
    }
}

/// The text (German, for the operator) for the stored values of the wrong form in one section:
/// which value, and how to change it. `name` is empty for the defaults.
fn wrong_value_text(name: &str, section: &Value) -> String {
    let mut wrong: Vec<String> = section["hosts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|host| !settings::is_host_name(host))
        .map(|host| {
            format!(
                "hosts: \"{}\" ist kein Hostname (nur den Namen eintragen, ohne https:// und ohne \
                 Port, zum Beispiel www.example.org)",
                host.trim()
            )
        })
        .collect();
    if let Some(sitekey) = section["sitekey"]
        .as_str()
        .filter(|sitekey| !settings::is_sitekey(sitekey))
    {
        wrong.push(format!(
            "sitekey \"{}\" darf nur Buchstaben, Ziffern, „_“ und „-“ enthalten \
             (zum Beispiel sk_example-1)",
            sitekey.trim()
        ));
    }
    let (what, how) = if name.is_empty() {
        (
            "Die Standardwerte enthalten".to_string(),
            "PATCH /admin/v1/defaults oder MCP update_defaults".to_string(),
        )
    } else {
        (
            format!("Die Einbindung „{name}“ enthält"),
            format!("PATCH /admin/v1/integrations/{name} oder MCP update_integration"),
        )
    };
    format!(
        "{what} einen früher gespeicherten, falschen Wert: {}. Solange er so bleibt, können \
         Besucher abgewiesen werden. Beheben: den Wert ändern, per {how}.",
        wrong.join("; ")
    )
}

/// Stands in for an unusable secret, so that nothing matches it.
fn unguessable() -> Vec<u8> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).expect("system randomness");
    format!("{:032x}", u128::from_ne_bytes(random)).into_bytes()
}

/// Checks and resolves the sections and reads the secrets. An unusable secret is an error for the
/// integrations `strict` names; the others are kept out of service, so that one missing file
/// never locks the operator out. The same holds for a host or sitekey of the wrong form, stored
/// before it was checked: an error for `strict` (empty name: the defaults), else only a warning.
fn build(
    sections: &BTreeMap<String, Value>,
    stored: &Stored,
    loaded: &[IpList],
    strict: impl Fn(&str) -> bool,
    warn: bool,
) -> Result<(Settings, Problems), String> {
    let mut wrong_values: Vec<String> = Vec::new();
    let integrations: serde_json::Map<_, _> = sections
        .iter()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, body)| {
            // the title is for people and means nothing to the core
            let mut body = body.clone();
            if let Some(map) = body.as_object_mut() {
                map.remove("title");
            }
            (name.clone(), body)
        })
        .collect();
    let defaults = sections
        .get("")
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    let file: ConfigFile = serde_json::from_value(
        serde_json::json!({"defaults": defaults, "integration": integrations}),
    )
    .map_err(|e| e.to_string())?;
    let all = settings::resolve_all_with(&file, loaded, |name, error| {
        if strict(name) {
            return Err(error);
        }
        wrong_values.push(name.into());
        if warn {
            eprintln!(
                "warning: {}. Change it over the management API or MCP.",
                manage::plain_place(error.to_string())
            );
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    let mut problems = Problems::default();
    // a wrong host in the defaults reaches every integration that has no hosts of its own
    for from in wrong_values {
        let text = wrong_value_text(&from, &sections[&from]);
        for name in all.keys().filter(|name| {
            if from.is_empty() {
                sections
                    .get(*name)
                    .is_none_or(|own| own.get("hosts").is_none())
            } else {
                **name == from
            }
        }) {
            problems
                .value
                .entry(name.clone())
                .or_insert_with(|| text.clone());
        }
    }
    let settings = Settings::new(all, |name, i| {
        read_secret(name, i, stored).or_else(|problem| {
            if strict(name) {
                return Err(format!("[integration.{name}]: {problem}"));
            }
            problems.secret.insert(name.into(), problem);
            Ok(unguessable())
        })
    })?;
    Ok((settings, problems))
}

/// The sections of the configuration file for a new database, checked like before.
fn import(path: &Path, loaded: &[IpList]) -> Result<Vec<(String, Value)>, String> {
    eprintln!("New database: challenges from before this start are rejected.");
    let place = path.display();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            eprintln!("No file {place}: the database starts without integrations.");
            return Ok(Vec::new());
        }
        Err(e) => return Err(format!("{place} is not readable: {}", system_error(&e))),
    };
    let fail = |e: &dyn std::fmt::Display| format!("{place}: {e}");
    let all = settings::load(&text, loaded).map_err(|e| fail(&e))?;
    let count = all.len();
    Settings::new(all, |name, i| {
        let none = BTreeMap::new();
        let unused = secrets::Sealer::new(&[0; 32]);
        let stored = Stored {
            sealer: &unused,
            rows: &none,
        };
        read_secret(name, i, &stored).map_err(|problem| format!("[integration.{name}]: {problem}"))
    })
    .map_err(|e| fail(&e))?;

    let mut file: toml::Table = toml::from_str(&text).map_err(|e| fail(&e))?;
    let mut sections = Vec::new();
    if let Some(defaults) = file.remove("defaults") {
        sections.push((String::new(), defaults));
    }
    if let Some(toml::Value::Table(all)) = file.remove("integration") {
        sections.extend(all);
    }
    eprintln!("imported {count} integrations from {place}");
    sections
        .into_iter()
        .map(|(name, body)| {
            let mut body = serde_json::to_value(body).map_err(|e| fail(&e))?;
            manage::lower_case_hosts(&mut body);
            Ok((name, body))
        })
        .collect()
}

/// How domains are checked: the name server and what the DNS has to lead to.
pub(crate) struct Dns {
    resolver: Box<dyn dns::Resolver>,
    target: domains::Target,
}

pub struct Service {
    guard: Guard,
    db: Db,
    dns: Option<Dns>,
    /// Host names of the active domains; `None` while no domain is entered (everything is served).
    served: std::sync::RwLock<Option<std::collections::BTreeSet<String>>>,
    /// Held while settings change, so that changes happen one after the other.
    problems: Mutex<Problems>,
    lists_dir: PathBuf,
    /// The page of the management; `None`: no passkeys.
    origin: Option<passkey::Origin>,
    ceremonies: Mutex<auth::Ceremonies>,
    logins: auth::Logins,
    sealer: secrets::Sealer,
    attempts: Mutex<auth::Attempts>,
    /// The slots for checking a password without a session.
    hashing: Semaphore,
    /// The address of the public service, for the instructions on the page.
    public_url: Option<String>,
    /// Set by "update now"; the thread that keeps the IP lists fresh takes it.
    refresh: AtomicBool,
    /// Per integration and window width the start of the latest surge that is in the log.
    surges_logged: Mutex<BTreeMap<(String, u64), u64>>,
}

impl Deref for Service {
    type Target = Guard;

    fn deref(&self) -> &Guard {
        &self.guard
    }
}

impl Service {
    pub fn start(paths: Paths, loaded: &[IpList], now_ms: u64) -> Result<Self, String> {
        let place = paths.key.display();
        let bytes = std::fs::read(&paths.key)
            .map_err(|e| format!("signing key {place} is not readable: {}", system_error(&e)))?;
        let key = SigningKey::new(&bytes)
            .ok_or_else(|| format!("signing key {place} is shorter than 32 bytes"))?;
        let imported = std::cell::Cell::new(false);
        let db = Db::open(&paths.db, USED_MAX, now_ms, || {
            imported.set(true);
            import(&paths.config, loaded)
        })?;
        if !imported.get() && paths.config.exists() {
            eprintln!(
                "warning: {} is not read, the database already exists. Change integrations over \
                 the management API or MCP; the file can stay as it is.",
                paths.config.display()
            );
        }
        let sealer = secrets::Sealer::new(&bytes);
        let rows = db.secrets()?;
        let stored = Stored {
            sealer: &sealer,
            rows: &rows,
        };
        let (settings, problems) = build(&db.sections()?, &stored, loaded, |_| false, true)?;
        let guard = Guard::new(key, settings, loaded, Box::new(db.clone()));
        for &list in loaded {
            ip_lists::restore(&guard, &paths.lists, list);
        }
        let service = Self {
            guard,
            db,
            dns: None,
            served: std::sync::RwLock::new(None),
            problems: Mutex::new(problems),
            lists_dir: paths.lists,
            origin: None,
            ceremonies: Mutex::default(),
            logins: auth::Logins::default(),
            sealer,
            attempts: Mutex::default(),
            hashing: Semaphore::const_new(auth::HASHES_AT_ONCE),
            public_url: None,
            surges_logged: Mutex::default(),
            refresh: AtomicBool::new(false),
        };
        service.load_domains()?;
        Ok(service)
    }

    /// Switches the domain check on: with this resolver and these server addresses.
    pub fn with_dns(mut self, resolver: Box<dyn dns::Resolver>, target: domains::Target) -> Self {
        self.dns = Some(Dns { resolver, target });
        self
    }

    /// The address visitors reach the service at (`TORWACHE_PUBLIC_URL`).
    pub fn with_public_url(mut self, url: &str) -> Self {
        self.public_url = Some(url.trim_end_matches('/').to_string());
        self
    }

    pub fn public_url(&self) -> Option<&str> {
        self.public_url.as_deref()
    }

    fn problems(&self) -> MutexGuard<'_, Problems> {
        self.problems.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Like [`Guard::health`], with `secret_missing` for an integration that cannot work.
    pub fn health(&self) -> BTreeMap<String, &'static str> {
        let problems = self.problems();
        self.guard.health(|name| problems.faults(name))
    }

    /// For the log: which integration protects less or does not work, and why.
    pub fn warnings(&self) -> Vec<String> {
        let mut warnings = self.guard.warnings();
        for (name, problem) in &self.problems().secret {
            warnings.push(format!(
                "warning: [integration.{name}] does not work: {problem}"
            ));
        }
        warnings
    }

    /// For the log: integrations with unusual traffic, once per window.
    pub fn surge_warnings(&self, now_ms: u64) -> Vec<String> {
        let surges = self.guard.surges(now_ms).unwrap_or_else(|e| {
            eprintln!("{e}");
            BTreeMap::new()
        });
        let mut logged = self
            .surges_logged
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        surges
            .into_iter()
            .filter(|(name, surge)| {
                let key = (name.clone(), surge.hours);
                // the window of a day moves on every hour; one message per window is enough
                let due = logged
                    .get(&key)
                    .is_none_or(|&last| surge.time >= last + surge.hours * HOUR_MS);
                if due {
                    logged.insert(key, surge.time);
                }
                due
            })
            .map(|(name, surge)| {
                let window = match surge.hours {
                    1 => "one hour".to_string(),
                    hours => format!("{hours} hours"),
                };
                format!(
                    "warning: [integration.{name}] unusual traffic: {} challenges within {window}, usually at most {}",
                    surge.challenges, surge.usual
                )
            })
            .collect()
    }

    /// Regular upkeep: forgets what has expired and writes what was counted.
    pub fn maintain(&self, now_ms: u64) {
        if let Err(e) = self.guard.flush().and_then(|()| self.guard.prune(now_ms)) {
            eprintln!("{e}");
        }
        self.db.prune(now_ms);
        for warning in self.surge_warnings(now_ms) {
            eprintln!("{warning}");
        }
    }

    /// Asks for every loaded IP list to be fetched now instead of when it is due. The names of
    /// the lists that will be fetched; an error if none is loaded.
    pub fn request_refresh(&self) -> Result<Vec<&'static str>, manage::Failure> {
        let names: Vec<&'static str> = self.loaded_lists().iter().map(|l| l.name()).collect();
        if names.is_empty() {
            return Err(manage::Failure::Invalid(
                "no IP list is loaded: the operator has switched them all off".into(),
            ));
        }
        self.refresh.store(true, Ordering::SeqCst);
        Ok(names)
    }

    /// Whether somebody asked for an update since the last time; asking again starts afresh.
    pub(crate) fn take_refresh_request(&self) -> bool {
        self.refresh.swap(false, Ordering::SeqCst)
    }

    /// Takes over new content of a list after the checks and stores it on the volume.
    pub fn update_list(
        &self,
        list: IpList,
        files: &[String],
        now_ms: u64,
    ) -> Result<usize, String> {
        let entries = self
            .guard
            .update_list(list, files, now_ms)
            .map_err(|e| e.to_string())?;
        // if the volume fails, the list still counts until the next restart
        if let Err(e) = ip_lists::store(&self.lists_dir, list, files, now_ms) {
            eprintln!("IP list {}: not stored: {e}", list.name());
        }
        Ok(entries)
    }
}
