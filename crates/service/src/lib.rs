//! The service without HTTP: load and reload settings, challenges, solutions, tokens, counters.
//! The caller supplies the clock (milliseconds since 1970).

pub mod http;
pub mod ip_lists;
mod rate;
pub mod show;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};

use verification::settings::{self, Integration, IpList, Mode, Signal};
use verification::{ChallengeSpec, Confirmation, Reason, SigningKey, UsedList};

use crate::ip_lists::Loaded;

/// The used list is at most this long; when it is full, nothing old is pushed out.
const USED_MAX: usize = 100_000;
/// Additional bits from `raise_at` on.
const RATE_EXTRA_BITS: u8 = 2;
/// All surcharges together.
const MAX_EXTRA_BITS: u8 = 6;
const SECRET_MIN: usize = 16;
const ACTION_MAX: usize = 64;

pub struct Paths {
    pub config: PathBuf,
    pub key: PathBuf,
    pub used: PathBuf,
    /// Directory for the fetched IP lists.
    pub lists: PathBuf,
}

pub struct Request<'a> {
    pub sitekey: &'a str,
    pub action: &'a str,
    /// `navigator.webdriver`, as reported by the widget.
    pub automation: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Issued {
    pub challenge: String,
    pub bits: u8,
    pub min_age_ms: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    UnknownSitekey,
    BadOrigin,
    BadRequest,
    Rate { retry_after_s: u64 },
}

pub type Counters = BTreeMap<String, BTreeMap<&'static str, u64>>;

/// One list in `healthz`.
pub struct ListStatus {
    pub name: &'static str,
    /// `ok`, `stale` (no longer counted) or `missing`.
    pub state: &'static str,
    pub age_hours: Option<u64>,
    pub entries: usize,
}

/// Counter names per list: hit on a challenge, raised difficulty, hit on a solution.
fn list_counters(list: IpList) -> [&'static str; 3] {
    match list {
        IpList::Tor => ["tor_hit", "tor_raised", "tor_solve_hit"],
        IpList::SpamhausDrop => [
            "spamhaus_drop_hit",
            "spamhaus_drop_raised",
            "spamhaus_drop_solve_hit",
        ],
        IpList::Datacenter => [
            "datacenter_hit",
            "datacenter_raised",
            "datacenter_solve_hit",
        ],
    }
}

/// A checked configuration file including the secrets.
struct Config {
    integrations: BTreeMap<String, Integration>,
    /// per `sitekey`: name of the integration and its secret
    secrets: HashMap<String, (String, Vec<u8>)>,
}

impl Config {
    fn read(path: &Path, loaded: &[IpList]) -> Result<Self, String> {
        let integrations = integrations(path, loaded)?;
        let mut secrets = HashMap::new();
        for (name, i) in &integrations {
            let place = format!(
                "[integration.{name}]: secret_file {}",
                i.secret_file.display()
            );
            let content = std::fs::read(&i.secret_file)
                .map_err(|e| format!("{place} is not readable: {}", system_error(&e)))?;
            let secret = content.trim_ascii_end();
            if secret.len() < SECRET_MIN {
                return Err(format!("{place} has fewer than {SECRET_MIN} characters"));
            }
            secrets.insert(i.sitekey.clone(), (name.clone(), secret.to_vec()));
        }
        Ok(Self {
            integrations,
            secrets,
        })
    }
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

/// Only the settings, without secrets (for `show`).
fn integrations(path: &Path, loaded: &[IpList]) -> Result<BTreeMap<String, Integration>, String> {
    let place = path.display();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{place} is not readable: {}", system_error(&e)))?;
    let all = settings::load(&text, loaded).map_err(|e| format!("{place}: {e}"))?;
    if all.is_empty() {
        return Err(format!("{place}: no integration configured"));
    }
    Ok(all)
}

/// Check step for `check`: the same rules as when loading, without changing anything.
pub fn check_file(path: &Path, loaded: &[IpList]) -> Result<Vec<String>, String> {
    Config::read(path, loaded).map(|c| c.integrations.into_keys().collect())
}

/// Host of an `Origin` such as `https://www.example.org:8443`.
fn origin_host(origin: &str) -> Option<&str> {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))?;
    match rest.strip_prefix('[') {
        Some(v6) => v6.split_once(']').map(|(host, _)| host),
        None => rest.split(':').next(),
    }
}

fn allows(i: &Integration, host: &str) -> bool {
    i.hosts.value.iter().any(|h| h.eq_ignore_ascii_case(host))
}

/// The exemption list exempts from the rate limit and from soft signals.
fn is_exempt(i: &Integration, ip: IpAddr) -> bool {
    i.exempt_ips.value.iter().any(|net| net.contains(ip))
}

/// After a panic in another thread, work continues with the data.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Service {
    config_path: PathBuf,
    loaded: Vec<IpList>,
    key: SigningKey,
    config: RwLock<Arc<Config>>,
    used: Mutex<UsedList>,
    rates: Mutex<rate::Rates>,
    counters: Mutex<Counters>,
    lists_dir: PathBuf,
    lists: RwLock<Vec<(IpList, Loaded)>>,
}

impl Service {
    pub fn start(paths: Paths, loaded: &[IpList], now_ms: u64) -> Result<Self, String> {
        let place = paths.key.display();
        let bytes = std::fs::read(&paths.key)
            .map_err(|e| format!("signing key {place} is not readable: {}", system_error(&e)))?;
        let key = SigningKey::new(&bytes)
            .ok_or_else(|| format!("signing key {place} is shorter than 32 bytes"))?;
        let config = Config::read(&paths.config, loaded)?;
        let used = UsedList::open(&paths.used, USED_MAX, now_ms);
        let lists = loaded
            .iter()
            .filter_map(|&l| Some((l, ip_lists::restore(&paths.lists, l)?)))
            .collect();
        Ok(Self {
            lists_dir: paths.lists,
            lists: RwLock::new(lists),
            config_path: paths.config,
            loaded: loaded.to_vec(),
            key,
            config: RwLock::new(Arc::new(config)),
            used: Mutex::new(used),
            rates: Mutex::default(),
            counters: Mutex::default(),
        })
    }

    /// Reads file and secrets again. On an error the last good version stays in force.
    pub fn reload(&self) -> Result<(), String> {
        let new = Arc::new(Config::read(&self.config_path, &self.loaded)?);
        *self.config.write().unwrap_or_else(PoisonError::into_inner) = new;
        Ok(())
    }

    fn config(&self) -> Arc<Config> {
        self.config
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Takes over new content of a list after the checks and stores it on the volume.
    pub fn update_list(
        &self,
        list: IpList,
        files: &[String],
        now_ms: u64,
    ) -> Result<usize, String> {
        let loaded = {
            let lists = self.read_lists();
            let current = lists.iter().find(|(l, _)| *l == list).map(|(_, c)| c);
            ip_lists::accept(list, files, current, now_ms).map_err(|e| e.to_string())?
        };
        let entries = loaded.set.len();
        // if the volume fails, the list still counts until the next restart
        if let Err(e) = ip_lists::store(&self.lists_dir, list, files, now_ms) {
            eprintln!("IP list {}: not stored: {e}", ip_lists::name(list));
        }
        let mut lists = self.lists.write().unwrap_or_else(PoisonError::into_inner);
        lists.retain(|(l, _)| *l != list);
        lists.push((list, loaded));
        Ok(entries)
    }

    fn read_lists(&self) -> RwLockReadGuard<'_, Vec<(IpList, Loaded)>> {
        self.lists.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn fetched_ms(&self, list: IpList) -> Option<u64> {
        let lists = self.read_lists();
        let found = lists.iter().find(|(l, _)| *l == list);
        found.map(|(_, c)| c.fetched_ms)
    }

    /// Age and size of every list the service loads.
    pub fn list_status(&self, now_ms: u64) -> Vec<ListStatus> {
        let lists = self.read_lists();
        self.loaded
            .iter()
            .map(|&list| {
                let loaded = lists.iter().find(|(l, _)| *l == list).map(|(_, c)| c);
                ListStatus {
                    name: ip_lists::name(list),
                    state: match loaded {
                        None => "missing",
                        Some(c) if c.is_fresh(now_ms) => "ok",
                        Some(_) => "stale",
                    },
                    age_hours: loaded.map(|c| c.age_hours(now_ms)),
                    entries: loaded.map_or(0, |c| c.set.len()),
                }
            })
            .collect()
    }

    /// The lists an address is on, with what the integration does about each. Lists that are
    /// off or stale do not appear.
    fn list_hits(&self, i: &Integration, ip: IpAddr, now_ms: u64) -> Vec<(IpList, Signal)> {
        let lists = self.read_lists();
        lists
            .iter()
            .filter(|(_, c)| c.is_fresh(now_ms) && c.set.contains(ip))
            .map(|&(list, _)| match list {
                IpList::Tor => (list, i.tor),
                IpList::SpamhausDrop => (list, i.spamhaus_drop),
                IpList::Datacenter => (list, i.datacenter),
            })
            .filter(|(_, s)| s.mode.value != Mode::Off)
            .collect()
    }

    fn count(&self, integration: &str, what: &'static str) {
        let mut all = lock(&self.counters);
        *all.entry(integration.to_string())
            .or_default()
            .entry(what)
            .or_default() += 1;
    }

    pub fn challenge(
        &self,
        request: &Request,
        origin: Option<&str>,
        ip: IpAddr,
        now_ms: u64,
    ) -> Result<Issued, Rejection> {
        let config = self.config();
        let (name, i) = config
            .integrations
            .iter()
            .find(|(_, i)| i.sitekey == request.sitekey)
            .ok_or(Rejection::UnknownSitekey)?;
        let host = origin
            .and_then(origin_host)
            .filter(|host| allows(i, host))
            .ok_or(Rejection::BadOrigin)?;
        if request.action.is_empty() || request.action.len() > ACTION_MAX {
            return Err(Rejection::BadRequest);
        }

        // soft signals do not add up: the largest surcharge applies
        let mut extra = 0;
        if !is_exempt(i, ip) {
            if request.automation && i.automation.mode.value != Mode::Off {
                self.count(name, "automation_hit");
                if i.automation.mode.value == Mode::Raise {
                    self.count(name, "automation_raised");
                    extra = i.automation.extra_bits.value;
                }
            }
            for (list, signal) in self.list_hits(i, ip, now_ms) {
                let [hit, raised, _] = list_counters(list);
                self.count(name, hit);
                if signal.mode.value == Mode::Raise {
                    self.count(name, raised);
                    extra = extra.max(signal.extra_bits.value);
                }
            }
            if i.rate_on.value {
                let number = lock(&self.rates)
                    .count(name, ip, i.window_s.value, i.reject_at.value, now_ms)
                    .map_err(|retry_after_s| {
                        self.count(name, "rate_limited");
                        Rejection::Rate { retry_after_s }
                    })?;
                if number >= i.raise_at.value {
                    self.count(name, "rate_raised");
                    extra += RATE_EXTRA_BITS;
                }
            }
        }

        let spec = ChallengeSpec {
            sitekey: &i.sitekey,
            action: request.action,
            host: &host.to_ascii_lowercase(),
            bits: i.pow_bits.value + extra.min(MAX_EXTRA_BITS),
            min_age_ms: if i.min_age_on.value {
                i.min_age_ms.value
            } else {
                0
            },
        };
        let mut random = [0; 16];
        getrandom::fill(&mut random).expect("system randomness");
        self.count(name, "challenge");
        Ok(Issued {
            challenge: self.key.challenge(&spec, random, now_ms),
            bits: spec.bits,
            min_age_ms: spec.min_age_ms,
        })
    }

    pub fn solve(
        &self,
        challenge: &str,
        nonce: u64,
        ip: IpAddr,
        now_ms: u64,
    ) -> Result<String, Reason> {
        let token = self
            .key
            .solve(challenge, nonce, now_ms)
            .inspect_err(|reason| {
                let config = self.config();
                let name = self
                    .key
                    .sitekey_of(challenge)
                    .and_then(|s| config.secrets.get(&s));
                self.count(name.map_or("-", |(name, _)| name), reason.code());
            })?;
        let config = self.config();
        let integration = self
            .key
            .sitekey_of(challenge)
            .and_then(|s| config.secrets.get(&s))
            .and_then(|(name, _)| config.integrations.get_key_value(name));
        if let Some((name, i)) = integration
            && !is_exempt(i, ip)
        {
            for (list, _) in self.list_hits(i, ip, now_ms) {
                self.count(name, list_counters(list)[2]);
            }
        }
        Ok(token)
    }

    /// Checks a token for the operator's server and consumes it.
    /// Only siteverify leaves the expected action to the operator.
    pub fn verify<'a>(
        &self,
        secret: &str,
        token: &str,
        action: impl Into<Option<&'a str>>,
        now_ms: u64,
    ) -> Result<Confirmation, Reason> {
        let config = self.config();
        let name = RefCell::new("-");
        let secret_of = |sitekey: &str| {
            config.secrets.get(sitekey).map(|(n, s)| {
                name.replace(n);
                s.as_slice()
            })
        };
        let result = self.key.redeem(
            token,
            secret.as_bytes(),
            action,
            secret_of,
            &mut lock(&self.used),
            now_ms,
        );
        let what = result.as_ref().map_or_else(|r| r.code(), |_| "ok");
        self.count(*name.borrow(), what);
        result
    }

    /// May a page with this `Origin` read the response (CORS)?
    pub fn allowed_origin(&self, origin: &str) -> bool {
        origin_host(origin)
            .is_some_and(|host| self.config().integrations.values().any(|i| allows(i, host)))
    }

    /// Per integration `ok` or `weakened` (minimum age or rate off).
    pub fn health(&self) -> BTreeMap<String, &'static str> {
        self.config()
            .integrations
            .iter()
            .map(|(name, i)| {
                let state = if i.weakened() { "weakened" } else { "ok" };
                (name.clone(), state)
            })
            .collect()
    }

    /// For the log: which integration protects less, and why.
    pub fn warnings(&self) -> Vec<String> {
        let config = self.config();
        let weakened = config.integrations.iter().filter(|(_, i)| i.weakened());
        weakened
            .map(|(name, i)| {
                let off = match (i.min_age_on.value, i.rate_on.value) {
                    (false, false) => "minimum age and rate",
                    (false, true) => "minimum age",
                    _ => "rate",
                };
                format!("warning: [integration.{name}] protects less, switched off: {off}")
            })
            .collect()
    }

    pub fn counters(&self) -> Counters {
        lock(&self.counters).clone()
    }

    /// Forgets expired rate windows and with them the IPs in them.
    pub fn prune(&self, now_ms: u64) {
        lock(&self.rates).prune(now_ms);
    }
}
