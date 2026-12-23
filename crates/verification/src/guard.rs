//! The guard of one instance: settings, challenges, solutions, tokens, rate, IP lists, counts.
//! The service and a host system run the same code; the caller supplies the clock (milliseconds
//! since 1970) and the store.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};

use crate::ip_list::{ListError, Loaded};
use crate::rate::{Rates, Source};
use crate::settings::{Integration, IpList, Mode, Signal};
use crate::statistics::{
    self, Count, Resolution, Statistics, StatisticsError, StatisticsQuery, Surge,
};
use crate::{ChallengeSpec, Confirmation, Reason, SigningKey, Store};

/// Additional bits from `raise_at` on.
const RATE_EXTRA_BITS: u8 = 2;
/// Additional bits from `slow_at` on, about 16 times the work. This brakes a bulk sender instead
/// of refusing the address; more would outlast the widget's attempt on a slow phone.
const RATE_SLOW_EXTRA_BITS: u8 = 4;
/// Within one hour, this many times `slow_at` slows an address too: a sender that stays just
/// under `slow_at` in every window would otherwise never pay the higher price.
const RATE_HOUR_FACTOR: u32 = 4;
/// All surcharges together.
const MAX_EXTRA_BITS: u8 = 6;
/// No surcharge makes a challenge harder than this: more would let slow devices run into the
/// widget's time limit of one attempt.
const MAX_RAISED_BITS: u8 = 22;
/// A shorter secret of an operator's server is refused.
pub const SECRET_MIN: usize = 16;
const ACTION_MAX: usize = 64;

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
    /// Whether the widget shows that the check is complete.
    pub done_message: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    UnknownSitekey,
    BadOrigin,
    BadRequest,
}

/// Counted but not yet handed to the store: per integration, name and start of the hour.
type Pending = BTreeMap<(String, &'static str, u64), u64>;

/// State of one IP list.
pub struct ListStatus {
    pub name: &'static str,
    /// `ok`, `stale` (no longer counted) or `missing`.
    pub state: &'static str,
    pub age_hours: Option<u64>,
    pub entries: usize,
}

/// The integrations together with their secrets.
pub struct Settings {
    integrations: BTreeMap<String, Integration>,
    /// per `sitekey`: name of the integration and its secret
    secrets: HashMap<String, (String, Vec<u8>)>,
}

/// Names only: secrets never end up in a log.
impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.integrations.keys()).finish()
    }
}

impl Settings {
    /// `secret_of` reads the secret of an integration from wherever the host keeps it.
    pub fn new(
        integrations: BTreeMap<String, Integration>,
        mut secret_of: impl FnMut(&str, &Integration) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let mut secrets = HashMap::new();
        for (name, i) in &integrations {
            let content = secret_of(name, i)?;
            let secret = content.trim_ascii_end();
            if secret.len() < SECRET_MIN {
                return Err(format!(
                    "[integration.{name}]: the secret has fewer than {SECRET_MIN} characters"
                ));
            }
            secrets.insert(i.sitekey.clone(), (name.clone(), secret.to_vec()));
        }
        Ok(Self {
            integrations,
            secrets,
        })
    }

    pub fn integrations(&self) -> &BTreeMap<String, Integration> {
        &self.integrations
    }

    /// The one integration with this secret; none if several share it.
    fn owner_of(&self, key: &SigningKey, secret: &str) -> Option<&str> {
        let mut owners = self
            .secrets
            .values()
            .filter(|(_, s)| key.equal(secret.as_bytes(), s));
        match (owners.next(), owners.next()) {
            (Some((name, _)), None) => Some(name),
            _ => None,
        }
    }

    fn by_sitekey(&self, sitekey: &str) -> Option<(&String, &Integration)> {
        let (name, _) = self.secrets.get(sitekey)?;
        self.integrations.get_key_value(name)
    }
}

/// Counter names per list: hit on a challenge, raised difficulty, raised further because the
/// list as a whole is busy, hit on a solution.
fn list_counters(list: IpList) -> [&'static str; 4] {
    match list {
        IpList::Tor => ["tor_hit", "tor_raised", "tor_slowed", "tor_solve_hit"],
        IpList::SpamhausDrop => [
            "spamhaus_drop_hit",
            "spamhaus_drop_raised",
            "spamhaus_drop_slowed",
            "spamhaus_drop_solve_hit",
        ],
        IpList::Datacenter => [
            "datacenter_hit",
            "datacenter_raised",
            "datacenter_slowed",
            "datacenter_solve_hit",
        ],
    }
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

pub struct Guard {
    key: SigningKey,
    store: Box<dyn Store>,
    /// The IP lists the host loads.
    loaded: Vec<IpList>,
    settings: RwLock<Arc<Settings>>,
    rates: Mutex<Rates>,
    pending: Mutex<Pending>,
    lists: RwLock<Vec<(IpList, Loaded)>>,
}

impl Guard {
    pub fn new(
        key: SigningKey,
        settings: Settings,
        loaded: &[IpList],
        store: Box<dyn Store>,
    ) -> Self {
        Self {
            key,
            store,
            loaded: loaded.to_vec(),
            settings: RwLock::new(Arc::new(settings)),
            rates: Mutex::default(),
            pending: Mutex::default(),
            lists: RwLock::default(),
        }
    }

    /// Puts new settings in force, at once for new challenges.
    pub fn replace(&self, settings: Settings) {
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(settings);
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn loaded_lists(&self) -> &[IpList] {
        &self.loaded
    }

    /// Takes over new content of a list after the checks and returns the number of entries.
    /// A copy kept from before is handed in the same way, with the time it was fetched.
    pub fn update_list(
        &self,
        list: IpList,
        files: &[String],
        fetched_ms: u64,
    ) -> Result<usize, ListError> {
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let loaded = {
            let lists = self.read_lists();
            let current = lists.iter().find(|(l, _)| *l == list).map(|(_, c)| c);
            Loaded::accept(list, &files, current, fetched_ms)?
        };
        let entries = loaded.set.len();
        let mut lists = self.lists.write().unwrap_or_else(PoisonError::into_inner);
        lists.retain(|(l, _)| *l != list);
        lists.push((list, loaded));
        Ok(entries)
    }

    fn read_lists(&self) -> RwLockReadGuard<'_, Vec<(IpList, Loaded)>> {
        self.lists.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// When the list in use was fetched.
    pub fn fetched_ms(&self, list: IpList) -> Option<u64> {
        let lists = self.read_lists();
        let found = lists.iter().find(|(l, _)| *l == list);
        found.map(|(_, c)| c.fetched_ms)
    }

    /// Age and size of every list the host loads.
    pub fn list_status(&self, now_ms: u64) -> Vec<ListStatus> {
        let lists = self.read_lists();
        self.loaded
            .iter()
            .map(|&list| {
                let loaded = lists.iter().find(|(l, _)| *l == list).map(|(_, c)| c);
                ListStatus {
                    name: list.name(),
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

    fn count(&self, integration: &str, what: &'static str, now_ms: u64) {
        let key = (integration.to_string(), what, Resolution::Hour.slot(now_ms));
        *lock(&self.pending).entry(key).or_default() += 1;
    }

    /// Hands what was counted since the last time to the store. If the store fails, it is kept
    /// for the next attempt.
    pub fn flush(&self) -> Result<(), String> {
        let pending = std::mem::take(&mut *lock(&self.pending));
        if pending.is_empty() {
            return Ok(());
        }
        // every hour also adds to its day
        let mut slots: BTreeMap<(&str, &str, Resolution, u64), u64> = BTreeMap::new();
        for ((integration, name, hour_ms), &count) in &pending {
            for resolution in Resolution::ALL {
                let key = (
                    integration.as_str(),
                    *name,
                    resolution,
                    resolution.slot(*hour_ms),
                );
                *slots.entry(key).or_default() += count;
            }
        }
        let counts: Vec<Count> = slots
            .into_iter()
            .map(|((integration, name, resolution, time_ms), count)| Count {
                integration: integration.into(),
                name: name.into(),
                resolution,
                time_ms,
                count,
            })
            .collect();
        self.store.add(&counts).inspect_err(|_| {
            let mut now_pending = lock(&self.pending);
            for (key, count) in pending {
                *now_pending.entry(key).or_default() += count;
            }
        })
    }

    /// Additional bits for this visitor.
    fn surcharge(
        &self,
        name: &str,
        i: &Integration,
        automation: bool,
        ip: IpAddr,
        now_ms: u64,
    ) -> u8 {
        // soft signals do not add up: the largest surcharge applies
        let mut extra = 0;
        if automation && i.automation.mode.value != Mode::Off {
            self.count(name, "automation_hit", now_ms);
            if i.automation.mode.value == Mode::Raise {
                self.count(name, "automation_raised", now_ms);
                extra = i.automation.extra_bits.value;
            }
        }
        for (list, signal) in self.list_hits(i, ip, now_ms) {
            let [hit, raised, slowed, _] = list_counters(list);
            self.count(name, hit, now_ms);
            if signal.mode.value == Mode::Raise {
                self.count(name, raised, now_ms);
                let mut bits = signal.extra_bits.value;
                // Spread over many listed addresses, a sender stays below the rate of each one.
                if i.rate_on.value {
                    let source = Source::List(list);
                    let number = lock(&self.rates).count(name, source, i.window_s.value, now_ms);
                    if number.window >= i.slow_at.value {
                        self.count(name, slowed, now_ms);
                        bits = bits.max(RATE_SLOW_EXTRA_BITS);
                    }
                }
                extra = extra.max(bits);
            }
        }
        if i.rate_on.value {
            let number =
                lock(&self.rates).count(name, Source::Sender(ip), i.window_s.value, now_ms);
            let hour_limit = i.slow_at.value.saturating_mul(RATE_HOUR_FACTOR);
            if number.window >= i.slow_at.value || number.hour >= hour_limit {
                self.count(name, "rate_slowed", now_ms);
                extra += RATE_SLOW_EXTRA_BITS;
            } else if number.window >= i.raise_at.value {
                self.count(name, "rate_raised", now_ms);
                extra += RATE_EXTRA_BITS;
            }
        }
        extra
            .min(MAX_EXTRA_BITS)
            .min(MAX_RAISED_BITS.saturating_sub(i.pow_bits.value))
    }

    pub fn challenge(
        &self,
        request: &Request,
        origin: Option<&str>,
        ip: IpAddr,
        now_ms: u64,
    ) -> Result<Issued, Rejection> {
        let settings = self.settings();
        let (name, i) = settings
            .by_sitekey(request.sitekey)
            .ok_or(Rejection::UnknownSitekey)?;
        let Some(host) = origin.and_then(origin_host).filter(|host| allows(i, host)) else {
            self.count(name, "bad_origin", now_ms);
            return Err(Rejection::BadOrigin);
        };
        if request.action.is_empty() || request.action.len() > ACTION_MAX {
            return Err(Rejection::BadRequest);
        }

        // switched off: the widget on the page keeps working, but nothing can reject or slow it
        let checked = i.active.value;
        let extra = if checked && !is_exempt(i, ip) {
            self.surcharge(name, i, request.automation, ip, now_ms)
        } else {
            0
        };

        let spec = ChallengeSpec {
            sitekey: &i.sitekey,
            action: request.action,
            host: &host.to_ascii_lowercase(),
            bits: i.pow_bits.value + extra,
            min_age_ms: if checked && i.min_age_on.value {
                i.min_age_ms.value
            } else {
                0
            },
        };
        let mut random = [0; 16];
        getrandom::fill(&mut random).expect("system randomness");
        self.count(name, "challenge", now_ms);
        Ok(Issued {
            challenge: self.key.challenge(&spec, random, now_ms),
            bits: spec.bits,
            min_age_ms: spec.min_age_ms,
            done_message: i.done_message.value,
        })
    }

    pub fn solve(
        &self,
        challenge: &str,
        nonce: u64,
        ip: IpAddr,
        now_ms: u64,
    ) -> Result<String, Reason> {
        let result = self.key.solve(challenge, nonce, now_ms);
        let settings = self.settings();
        let integration = self
            .key
            .sitekey_of(challenge)
            .and_then(|s| settings.by_sitekey(&s));
        let token = result.inspect_err(|reason| {
            let name = integration.map_or("-", |(name, _)| name.as_str());
            self.count(name, reason.code(), now_ms);
        })?;
        if let Some((name, i)) = integration {
            self.count(name, "solved", now_ms);
            if i.active.value && !is_exempt(i, ip) {
                for (list, _) in self.list_hits(i, ip, now_ms) {
                    self.count(name, list_counters(list)[3], now_ms);
                }
            }
        }
        Ok(token)
    }

    /// The answer for a switched-off integration: it passes without a token. The operator's
    /// server still compares host and action, so both come from the token if it has one.
    fn unchecked(
        &self,
        settings: &Settings,
        secret: &str,
        token: &str,
        action: Option<&str>,
        now_ms: u64,
    ) -> Option<Confirmation> {
        // A genuine token says which integration is asked for. Without one, only the secret
        // does: then every integration with this secret must be switched off.
        let mut asked: Vec<_> = settings
            .secrets
            .iter()
            .filter(|(_, (_, s))| self.key.equal(secret.as_bytes(), s))
            .filter_map(|(sitekey, (name, _))| {
                let i = settings.integrations.get(name)?;
                Some((name, i, self.key.host_and_action(token, sitekey)))
            })
            .collect();
        if asked.iter().any(|(_, _, signed)| signed.is_some()) {
            asked.retain(|(_, _, signed)| signed.is_some());
        }
        if asked.iter().any(|(_, i, _)| i.active.value) {
            return None;
        }
        asked.sort_by_key(|(name, ..)| *name);
        let (name, i, signed) = asked.into_iter().next()?;
        self.count(name, "unchecked", now_ms);
        let (hostname, signed_action) = match signed {
            Some(signed) => signed,
            None => (i.hosts.value.first()?.clone(), "default".into()),
        };
        Some(Confirmation {
            hostname,
            action: action.map_or(signed_action, String::from),
            issued_ms: now_ms,
            checked: false,
        })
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
        let settings = self.settings();
        let action = action.into();
        if let Some(passed) = self.unchecked(&settings, secret, token, action, now_ms) {
            return Ok(passed);
        }
        let name = RefCell::new("-");
        let secret_of = |sitekey: &str| {
            settings.secrets.get(sitekey).map(|(n, s)| {
                name.replace(n);
                s.as_slice()
            })
        };
        let result = self.key.redeem(
            token,
            secret.as_bytes(),
            action,
            secret_of,
            &*self.store,
            now_ms,
        );
        let what = result.as_ref().map_or_else(|r| r.code(), |_| "ok");
        // a request without a readable token still belongs to the way its secret names
        let name = match *name.borrow() {
            "-" => settings.owner_of(&self.key, secret).unwrap_or("-"),
            known => known,
        };
        self.count(name, "verification", now_ms);
        self.count(name, what, now_ms);
        result
    }

    /// May a page with this `Origin` read the response (CORS)?
    pub fn allowed_origin(&self, origin: &str) -> bool {
        origin_host(origin).is_some_and(|host| {
            self.settings()
                .integrations
                .values()
                .any(|i| allows(i, host))
        })
    }

    /// The [`Integration::state`] of every integration; `faults` says for which one the host
    /// cannot read the secret (first) or holds a stored value of the wrong form (second).
    pub fn health(&self, faults: impl Fn(&str) -> (bool, bool)) -> BTreeMap<String, &'static str> {
        self.settings()
            .integrations
            .iter()
            .map(|(name, i)| {
                let (secret_missing, wrong_value) = faults(name);
                (name.clone(), i.state(secret_missing, wrong_value))
            })
            .collect()
    }

    /// For the log: which integration protects less, and why.
    pub fn warnings(&self) -> Vec<String> {
        let settings = self.settings();
        settings
            .integrations
            .iter()
            .filter_map(|(name, i)| {
                let off = match (i.active.value, i.min_age_on.value, i.rate_on.value) {
                    (false, _, _) => "everything (active)",
                    (true, false, false) => "minimum age and rate",
                    (true, false, true) => "minimum age",
                    (true, true, false) => "rate",
                    (true, true, true) => return None,
                };
                Some(format!(
                    "warning: [integration.{name}] protects less, switched off: {off}"
                ))
            })
            .collect()
    }

    /// Sums and history per integration. What is counted but not yet stored is stored first.
    pub fn statistics(
        &self,
        query: &StatisticsQuery,
        now_ms: u64,
    ) -> Result<Statistics, StatisticsError> {
        let (resolution, from, to) = statistics::span(query, now_ms);
        self.flush().map_err(StatisticsError::Storage)?;
        let counts = self
            .store
            .counts(resolution, from, to)
            .map_err(StatisticsError::Storage)?;
        let active = self
            .settings()
            .integrations
            .iter()
            .map(|(name, i)| (name.clone(), i.active.value))
            .collect();
        let mut integrations = statistics::sum(counts, &active, query.integration.as_deref())?;
        // always about now, whatever span was asked for
        let mut surges = self.surges(now_ms).map_err(StatisticsError::Storage)?;
        for (name, shown) in &mut integrations {
            shown.surge = surges.remove(name);
        }
        let names = integrations
            .values()
            .flat_map(|i| i.totals.keys())
            .filter_map(|code| crate::describe(code))
            .map(|name| (name.code, name))
            .collect();
        Ok(Statistics {
            from,
            to,
            resolution,
            integrations,
            names,
        })
    }

    /// Integrations with unusually many challenges within this or the last hour, or over the last
    /// 24 hours, all addresses together. It only tells; nothing is made harder or refused because
    /// of it.
    pub fn surges(&self, now_ms: u64) -> Result<BTreeMap<String, Surge>, String> {
        self.flush()?;
        let from = Resolution::Hour.slot(now_ms.saturating_sub(statistics::SURGE_LOOKBACK_MS));
        let counts = self.store.counts(Resolution::Hour, from, now_ms + 1)?;
        Ok(statistics::surges(&counts, now_ms))
    }

    /// Forgets expired rate windows with the IPs in them, and history that is no longer kept.
    pub fn prune(&self, now_ms: u64) -> Result<(), String> {
        lock(&self.rates).prune(now_ms);
        for resolution in Resolution::ALL {
            let before = now_ms.saturating_sub(resolution.kept_ms());
            self.store.forget_counts(resolution, before)?;
        }
        Ok(())
    }
}
