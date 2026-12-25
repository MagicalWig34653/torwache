//! Settings per integration (KONZEPT.md section 6): built in → defaults (`[defaults]`) →
//! integration, inherited **per field**. A pure function over the text of the configuration file.

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, de::Error};

/// The IP lists the core knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IpList {
    Tor,
    SpamhausDrop,
    Datacenter,
}

/// Where a value comes from, so that an operator sees what is inherited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    BuiltIn,
    Defaults,
    Integration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting<T> {
    pub value: T,
    pub level: Level,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Off,
    Count,
    Raise,
}

/// A soft signal: it never rejects.
#[derive(Debug, Clone, Copy)]
pub struct Signal {
    pub mode: Setting<Mode>,
    pub extra_bits: Setting<u8>,
}

/// Address or network of the exemption list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    pub address: IpAddr,
    pub prefix: u8,
}

impl Network {
    /// `192.0.2.0/24` or a single address. `/0` would take every address and is not allowed.
    pub fn parse(text: &str) -> Option<Network> {
        let (address, prefix) = match text.split_once('/') {
            Some((a, p)) => (a, Some(p)),
            None => (text, None),
        };
        let address: IpAddr = address.parse().ok()?;
        let width = if address.is_ipv4() { 32 } else { 128 };
        let prefix = prefix.map_or(Some(width), |p| p.parse().ok())?;
        (1..=width)
            .contains(&prefix)
            .then_some(Network { address, prefix })
    }

    /// An IPv4 address written as IPv6 counts as IPv4.
    pub fn contains(&self, ip: IpAddr) -> bool {
        let same = |a: u128, b: u128, width: u32| {
            (a ^ b)
                .checked_shr(width - u32::from(self.prefix))
                .unwrap_or(0)
                == 0
        };
        match (self.address, ip.to_canonical()) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                same(net.to_bits().into(), ip.to_bits().into(), 32)
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => same(net.to_bits(), ip.to_bits(), 128),
            _ => false,
        }
    }
}

/// The resolved values of an integration.
#[derive(Debug)]
pub struct Integration {
    /// Off: nothing is checked for this way in; the settings stay.
    pub active: Setting<bool>,
    /// Off: the widget does not show that the check is complete; screen readers still hear it.
    pub done_message: Setting<bool>,
    pub sitekey: String,
    /// Where the stand-alone service reads the secret; a host system keeps it itself.
    pub secret_file: Option<PathBuf>,
    pub hosts: Setting<Vec<String>>,
    pub min_age_on: Setting<bool>,
    pub min_age_ms: Setting<u64>,
    pub pow_bits: Setting<u8>,
    pub rate_on: Setting<bool>,
    pub window_s: Setting<u32>,
    pub raise_at: Setting<u32>,
    pub slow_at: Setting<u32>,
    pub automation: Signal,
    pub tor: Signal,
    pub spamhaus_drop: Signal,
    pub datacenter: Signal,
    pub exempt_ips: Setting<Vec<Network>>,
}

impl Integration {
    /// The one place that says how an integration stands: `secret_missing` (the host cannot
    /// read its secret), `off`, `restricted` (a stored host or sitekey has the wrong form, so
    /// visitors are turned away), `weakened` (minimum age or rate off) or `ok`.
    pub fn state(&self, secret_missing: bool, wrong_value: bool) -> &'static str {
        if secret_missing {
            "secret_missing"
        } else if !self.active.value {
            "off"
        } else if wrong_value {
            "restricted"
        } else if !self.min_age_on.value || !self.rate_on.value {
            "weakened"
        } else {
            "ok"
        }
    }
}

#[derive(Debug)]
pub struct ConfigError(String);

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// The settings as written: the configuration file, or the same shape from a database.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct ConfigFile {
    defaults: Section,
    integration: BTreeMap<String, Section>,
}

/// `[defaults]` or `[integration.<name>]`, as written.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Section {
    sitekey: Option<String>,
    secret_file: Option<PathBuf>,
    hosts: Option<Vec<String>>,
    min_age: RawMinAge,
    pow: RawPow,
    rate: RawRate,
    automation: RawSignal,
    ip_lists: RawLists,
    exempt_ips: Option<Vec<String>>,
    done_message: Option<OnOff>,
    // last: the order of the fields decides the text for `[[defaults]]`
    active: Option<OnOff>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum OnOff {
    On,
    Off,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawMinAge {
    mode: Option<OnOff>,
    seconds: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawPow {
    bits: Option<u8>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawRate {
    mode: Option<OnOff>,
    window_s: Option<u32>,
    raise_at: Option<u32>,
    slow_at: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawSignal {
    mode: Option<Mode>,
    extra_bits: Option<u8>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RawLists {
    #[serde(deserialize_with = "short_or_table")]
    tor: RawSignal,
    #[serde(deserialize_with = "short_or_table")]
    spamhaus_drop: RawSignal,
    #[serde(deserialize_with = "short_or_table")]
    datacenter: RawSignal,
}

/// `tor = "off"` is the short form of `tor = { mode = "off" }`.
fn short_or_table<'de, D: Deserializer<'de>>(d: D) -> Result<RawSignal, D::Error> {
    let mut value = toml::Value::deserialize(d)?;
    if value.is_str() {
        value = toml::Value::Table([("mode".to_string(), value)].into_iter().collect());
    }
    value.try_into().map_err(D::Error::custom)
}

/// Checks the text of a configuration file and resolves it.
pub fn load(toml: &str, loaded: &[IpList]) -> Result<BTreeMap<String, Integration>, ConfigError> {
    let file: ConfigFile = toml::from_str(toml).map_err(|e| toml_error(toml, &e))?;
    resolve_all(&file, loaded)
}

/// Checks the settings and resolves every integration. `loaded` are the IP lists the service
/// loads; switching on a list that is not loaded is an error. The key of the map is the name of
/// the integration.
pub fn resolve_all(
    file: &ConfigFile,
    loaded: &[IpList],
) -> Result<BTreeMap<String, Integration>, ConfigError> {
    resolve_all_with(file, loaded, |_, error| Err(error))
}

/// Like [`resolve_all`], but the caller decides about a host or sitekey of the wrong form: it gets
/// the name of the integration (empty for the defaults) and may accept settings stored before the
/// form was checked.
pub fn resolve_all_with(
    file: &ConfigFile,
    loaded: &[IpList],
    mut wrong_form: impl FnMut(&str, ConfigError) -> Result<(), ConfigError>,
) -> Result<BTreeMap<String, Integration>, ConfigError> {
    let defaults = &file.defaults;
    if defaults.sitekey.is_some() || defaults.secret_file.is_some() {
        return Err(ConfigError(
            "[defaults]: sitekey and secret_file belong in the integration".into(),
        ));
    }
    check_section(defaults, "[defaults]", loaded)?;
    check_form(defaults, "[defaults]").or_else(|e| wrong_form("", e))?;

    let mut sitekeys = HashSet::new();
    let mut result = BTreeMap::new();
    for (name, own) in &file.integration {
        let place = format!("[integration.{name}]");
        if name == "ip_lists" {
            return Err(ConfigError(format!(
                "{place}: the name \"ip_lists\" is taken by the IP lists in healthz"
            )));
        }
        check_section(own, &place, loaded)?;
        check_form(own, &place).or_else(|e| wrong_form(name, e))?;
        let integration = resolve(&place, defaults, own, loaded)?;
        if !sitekeys.insert(integration.sitekey.clone()) {
            return Err(ConfigError(format!(
                "{place}: sitekey \"{}\" is used twice",
                integration.sitekey
            )));
        }
        result.insert(name.clone(), integration);
    }
    Ok(result)
}

/// Rewrites the message of the TOML parser. It repeats only key and mode names, never other
/// values: a secret entered by mistake must not end up in the log.
fn toml_error(text: &str, error: &toml::de::Error) -> ConfigError {
    let position = error.span().map_or(0, |s| s.start);
    let before = &text[..position];
    let line = before.matches('\n').count() + 1;
    let message = error.message().lines().next().unwrap_or_default();
    // `unknown field `x`, expected one of `a`, `b``: every second part is a name
    let mut names = message.split('`').skip(1).step_by(2);
    let mut unknown = |what: &str| {
        let name = names.next().unwrap_or_default();
        let allowed: Vec<&str> = names.by_ref().collect();
        format!("{what} \"{name}\". Allowed: {}", allowed.join(", "))
    };
    let what = if message.starts_with("unknown field") {
        unknown("unknown key")
    } else if message.starts_with("unknown variant") {
        unknown("unknown value")
    } else if message.starts_with("invalid type") || message.starts_with("invalid value") {
        // the name left of the last `=` in the same line, if there is one
        let start = before.rsplit('\n').next().unwrap_or_default();
        let name = start.rsplit_once('=').and_then(|(left, _)| {
            left.trim_end()
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
        });
        match name {
            Some(name) => format!("\"{name}\" has a value of the wrong type or size"),
            None => "value of the wrong type or size".into(),
        }
    } else if message.starts_with("duplicate key") {
        "a key appears twice".into()
    } else {
        "not valid TOML (check quotes, brackets and \"=\")".into()
    };
    ConfigError(format!("line {line}: {what}"))
}

fn in_range<T: PartialOrd + std::fmt::Display>(
    place: &str,
    field: &str,
    value: Option<T>,
    allowed: RangeInclusive<T>,
) -> Result<(), ConfigError> {
    match value {
        Some(v) if !allowed.contains(&v) => Err(ConfigError(format!(
            "{place}: {field} = {v} is outside the allowed range ({} to {})",
            allowed.start(),
            allowed.end()
        ))),
        _ => Ok(()),
    }
}

/// Checks every written value, even if another level overrides it: fixed ranges, and only an IP
/// list that the service loads can be switched on.
fn check_section(s: &Section, place: &str, loaded: &[IpList]) -> Result<(), ConfigError> {
    in_range(place, "min_age.seconds", s.min_age.seconds, 0.5..=5.0)?;
    in_range(place, "pow.bits", s.pow.bits, 10..=22)?;
    in_range(place, "rate.window_s", s.rate.window_s, 60..=3600)?;
    in_range(place, "rate.raise_at", s.rate.raise_at, 1..=100_000)?;
    in_range(place, "rate.slow_at", s.rate.slow_at, 1..=100_000)?;
    for (field, signal) in [
        ("automation", &s.automation),
        ("ip_lists.tor", &s.ip_lists.tor),
        ("ip_lists.spamhaus_drop", &s.ip_lists.spamhaus_drop),
        ("ip_lists.datacenter", &s.ip_lists.datacenter),
    ] {
        let field = format!("{field}.extra_bits");
        in_range(place, &field, signal.extra_bits, 1..=6)?;
    }
    networks(place, s.exempt_ips.as_deref())?;
    for (list, field, signal) in [
        (IpList::Tor, "tor", &s.ip_lists.tor),
        (
            IpList::SpamhausDrop,
            "spamhaus_drop",
            &s.ip_lists.spamhaus_drop,
        ),
        (IpList::Datacenter, "datacenter", &s.ip_lists.datacenter),
    ] {
        let mode = match signal.mode {
            Some(Mode::Count) => "count",
            Some(Mode::Raise) => "raise",
            Some(Mode::Off) | None => continue,
        };
        if !loaded.contains(&list) {
            return Err(ConfigError(format!(
                "{place}: ip_lists.{field} = \"{mode}\", but the service does not load this list. \
                 Set it to \"off\" or load the list in the service."
            )));
        }
    }
    Ok(())
}

/// Every host and the sitekey of one section, each written so that a browser can match it. All
/// wrong values are named in one message.
fn check_form(s: &Section, place: &str) -> Result<(), ConfigError> {
    let mut wrong = Vec::new();
    for host in s.hosts.iter().flatten().filter(|h| !is_host_name(h)) {
        wrong.push(format!(
            "hosts: \"{}\" is not a host name. Write only the name, without https:// and \
             without a port (example: www.example.org)",
            host.trim()
        ));
    }
    if let Some(sitekey) = s.sitekey.as_ref().filter(|k| !is_sitekey(k)) {
        wrong.push(format!(
            "sitekey \"{}\" may only have letters, digits, \"_\" and \"-\" \
             (example: sk_example-1)",
            sitekey.trim()
        ));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        // the place once, in front: a caller can rewrite it
        Err(ConfigError(format!("{place}: {}", wrong.join("; "))))
    }
}

/// A host name as in the `Origin` of a browser: labels of letters, digits and hyphens, separated
/// by single dots (no scheme, port, path, wildcard or trailing dot).
pub fn is_host_name(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// A sitekey is public (it stands in the HTML of the form): letters, digits, `_` and `-`.
pub fn is_sitekey(sitekey: &str) -> bool {
    sitekey
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn networks(place: &str, texts: Option<&[String]>) -> Result<Option<Vec<Network>>, ConfigError> {
    texts
        .map(|all| {
            all.iter()
                .map(|t| {
                    Network::parse(t).ok_or_else(|| {
                        ConfigError(format!(
                            "{place}: exempt_ips: \"{t}\" is not a valid address or network \
                             (example: 192.0.2.0/24, /0 is not allowed)"
                        ))
                    })
                })
                .collect()
        })
        .transpose()
}

fn pick<T>(built_in: T, defaults: Option<T>, own: Option<T>) -> Setting<T> {
    let (value, level) = match (own, defaults) {
        (Some(v), _) => (v, Level::Integration),
        (None, Some(v)) => (v, Level::Defaults),
        (None, None) => (built_in, Level::BuiltIn),
    };
    Setting { value, level }
}

fn signal(defaults: &RawSignal, own: &RawSignal) -> Signal {
    Signal {
        mode: pick(Mode::Count, defaults.mode, own.mode),
        extra_bits: pick(2, defaults.extra_bits, own.extra_bits),
    }
}

fn resolve(
    place: &str,
    defaults: &Section,
    own: &Section,
    loaded: &[IpList],
) -> Result<Integration, ConfigError> {
    let missing = |field: &str| ConfigError(format!("{place}: {field} is missing"));
    let sitekey = own.sitekey.clone().filter(|s| !s.is_empty());
    let mut hosts = pick(vec![], defaults.hosts.clone(), own.hosts.clone());
    if hosts.value.is_empty() {
        return Err(missing("hosts"));
    }
    // a host name is not case sensitive: keep one spelling
    for host in &mut hosts.value {
        host.make_ascii_lowercase();
    }

    // only the built-in value can still be switched on here (see `check_section`)
    let list = |list: IpList, defaults: &RawSignal, own: &RawSignal| {
        let mut s = signal(defaults, own);
        if !loaded.contains(&list) {
            s.mode = Setting {
                value: Mode::Off,
                level: Level::BuiltIn,
            };
        }
        s
    };
    let (d, o) = (&defaults.ip_lists, &own.ip_lists);

    let on = |s: Setting<OnOff>| Setting {
        value: matches!(s.value, OnOff::On),
        level: s.level,
    };
    let ms = |s: f64| (s * 1000.0).round() as u64;
    let integration = Integration {
        active: on(pick(OnOff::On, defaults.active, own.active)),
        done_message: on(pick(OnOff::On, defaults.done_message, own.done_message)),
        sitekey: sitekey.ok_or_else(|| missing("sitekey"))?,
        secret_file: own.secret_file.clone(),
        hosts,
        min_age_on: on(pick(OnOff::On, defaults.min_age.mode, own.min_age.mode)),
        min_age_ms: pick(
            1500,
            defaults.min_age.seconds.map(ms),
            own.min_age.seconds.map(ms),
        ),
        pow_bits: pick(18, defaults.pow.bits, own.pow.bits),
        rate_on: on(pick(OnOff::On, defaults.rate.mode, own.rate.mode)),
        window_s: pick(300, defaults.rate.window_s, own.rate.window_s),
        raise_at: pick(40, defaults.rate.raise_at, own.rate.raise_at),
        slow_at: pick(128, defaults.rate.slow_at, own.rate.slow_at),
        automation: signal(&defaults.automation, &own.automation),
        tor: list(IpList::Tor, &d.tor, &o.tor),
        spamhaus_drop: list(IpList::SpamhausDrop, &d.spamhaus_drop, &o.spamhaus_drop),
        datacenter: list(IpList::Datacenter, &d.datacenter, &o.datacenter),
        exempt_ips: pick(
            vec![],
            networks("[defaults]", defaults.exempt_ips.as_deref())?,
            networks(place, own.exempt_ips.as_deref())?,
        ),
    };
    if integration.slow_at.value < integration.raise_at.value {
        return Err(ConfigError(format!(
            "{place}: rate.slow_at is smaller than rate.raise_at"
        )));
    }
    Ok(integration)
}
