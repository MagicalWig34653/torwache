//! What an operator does with a running service: integrations, defaults and statistics. The
//! management API and MCP both call these, so both behave alike.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use verification::settings::{self, ConfigFile, Integration, IpList, Level, Mode, Setting, Signal};

use verification::StatisticsError;
pub use verification::StatisticsQuery;

use crate::db::{Author, ChangeRow, SecretChange};
use crate::{Problems, Service, Stored, build, http, ip_lists, secrets};

#[derive(Debug)]
pub enum Failure {
    NotFound(String),
    /// The request is wrong; nothing was changed.
    Invalid(String),
    /// Not let in; says no more than that.
    Denied(String),
    /// The database failed.
    Storage(String),
    /// Too many attempts, try later.
    TooMany(String),
}

impl Failure {
    pub fn message(&self) -> &str {
        match self {
            Failure::NotFound(m)
            | Failure::Invalid(m)
            | Failure::Denied(m)
            | Failure::Storage(m)
            | Failure::TooMany(m) => m,
        }
    }
}

const CHANGES_DEFAULT: usize = 50;
const CHANGES_MAX: usize = 500;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangesQuery {
    /// One integration, or everything.
    pub integration: Option<String>,
    /// 1 to 500, default 50.
    pub limit: Option<usize>,
}

/// Every value of a section by its path, `rate.reject_at`; lists stay whole.
fn flatten(prefix: &str, value: &Value, into: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(&path, inner, into);
            }
        }
        other => {
            into.insert(prefix.to_string(), other.clone());
        }
    }
}

fn flat(section: Option<&Value>) -> BTreeMap<String, Value> {
    let mut written = section.cloned().unwrap_or(Value::Null);
    write_out(&mut written);
    let mut into = BTreeMap::new();
    if written.is_object() {
        flatten("", &written, &mut into);
    }
    into
}

/// The fields that differ; a field that is not there reads `null` (it is inherited).
fn fields(before: Option<&Value>, after: Option<&Value>) -> Vec<Value> {
    let (before, after) = (flat(before), flat(after));
    let paths: std::collections::BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    paths
        .into_iter()
        .filter_map(|path| {
            let (from, to) = (before.get(path), after.get(path));
            (from != to).then(|| json!({"path": path, "from": from, "to": to}))
        })
        .collect()
}

fn shown_change(row: &ChangeRow) -> Value {
    json!({
        "id": row.id,
        "time": row.time_ms,
        "actor": row.actor,
        "via": row.via,
        "integration": (!row.name.is_empty()).then_some(&row.name),
        "action": row.action,
        "fields": fields(row.before.as_ref(), row.after.as_ref()),
    })
}

fn missing(name: &str) -> Failure {
    Failure::NotFound(format!("there is no integration \"{name}\""))
}

fn value<T>(value: impl Into<Value>, setting: &Setting<T>) -> Value {
    let from = match setting.level {
        Level::BuiltIn => "built_in",
        Level::Defaults => "defaults",
        Level::Integration => "integration",
    };
    json!({"value": value.into(), "from": from})
}

fn on(setting: &Setting<bool>) -> Value {
    value(if setting.value { "on" } else { "off" }, setting)
}

fn signal(s: &Signal) -> Value {
    let mode = match s.mode.value {
        Mode::Off => "off",
        Mode::Count => "count",
        Mode::Raise => "raise",
    };
    json!({"mode": value(mode, &s.mode), "extra_bits": value(s.extra_bits.value, &s.extra_bits)})
}

/// Every value that applies, in the shape in which it is written, with where it comes from.
fn values(i: &Integration, loaded: &[IpList]) -> Value {
    let list = |list: IpList, s: &Signal| {
        let mut shown = signal(s);
        shown["loaded"] = loaded.contains(&list).into();
        shown
    };
    let networks: Vec<String> = i
        .exempt_ips
        .value
        .iter()
        .map(|n| format!("{}/{}", n.address, n.prefix))
        .collect();
    json!({
        "active": on(&i.active),
        "hosts": value(i.hosts.value.clone(), &i.hosts),
        "min_age": {
            "mode": on(&i.min_age_on),
            "seconds": value(i.min_age_ms.value as f64 / 1000.0, &i.min_age_ms),
        },
        "pow": {"bits": value(i.pow_bits.value, &i.pow_bits)},
        "rate": {
            "mode": on(&i.rate_on),
            "window_s": value(i.window_s.value, &i.window_s),
            "raise_at": value(i.raise_at.value, &i.raise_at),
            "reject_at": value(i.reject_at.value, &i.reject_at),
        },
        "automation": signal(&i.automation),
        "ip_lists": {
            "tor": list(IpList::Tor, &i.tor),
            "spamhaus_drop": list(IpList::SpamhausDrop, &i.spamhaus_drop),
            "datacenter": list(IpList::Datacenter, &i.datacenter),
        },
        "exempt_ips": value(networks, &i.exempt_ips),
    })
}

fn view(
    name: &str,
    i: &Integration,
    own: Option<&Value>,
    problems: &Problems,
    loaded: &[IpList],
) -> Value {
    let (secret_missing, wrong_value) = problems.faults(name);
    let title = own.and_then(|o| o["title"].as_str()).unwrap_or(name);
    let mut shown = json!({
        "name": name,
        "title": title,
        "secret_source": if i.secret_file.is_some() { "file" } else { "stored" },
        "state": i.state(secret_missing, wrong_value),
        "sitekey": i.sitekey,
        "secret_file": i.secret_file,
        "values": values(i, loaded),
        "own": own,
    });
    if let Some(problem) = problems.text(name) {
        shown["problem"] = problem.into();
    }
    shown
}

/// A new name: letters, digits, `_` and `-`, so that it works in an address.
fn check_name(name: &str) -> Result<(), Failure> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let starts_well = name.starts_with(|c: char| c.is_ascii_alphanumeric());
    if starts_well && name.len() <= 64 && name.chars().all(allowed) {
        return Ok(());
    }
    Err(Failure::Invalid(
        "the name may have up to 64 letters, digits, \"_\" and \"-\" and starts with a letter \
         or digit"
            .into(),
    ))
}

/// The name people see: one line, not too long.
fn check_title(body: &Value) -> Result<(), Failure> {
    let Some(title) = body.get("title") else {
        return Ok(());
    };
    let fits = title.as_str().is_some_and(|t| {
        !t.trim().is_empty() && t.chars().count() <= 80 && !t.chars().any(char::is_control)
    });
    if fits {
        return Ok(());
    }
    Err(Failure::Invalid(
        "the title is one line of up to 80 characters".into(),
    ))
}

/// `tor = "raise"` is the short form of `tor = { mode = "raise" }`: write it out, so that a
/// change of one field keeps the other.
fn write_out(section: &mut Value) {
    if let Some(lists) = section.get_mut("ip_lists").and_then(Value::as_object_mut) {
        for list in lists.values_mut() {
            if let Some(mode) = list.as_str() {
                *list = json!({"mode": mode});
            }
        }
    }
}

/// JSON merge patch (RFC 7396): `null` removes a value, so that the inherited one applies.
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let target = target.as_object_mut().expect("just made an object");
    for (key, change) in patch {
        if change.is_null() {
            target.remove(key);
        } else {
            let entry = target.entry(key.clone()).or_insert(Value::Null);
            merge(entry, change);
            if entry.as_object().is_some_and(Map::is_empty) {
                target.remove(key);
            }
        }
    }
}

fn patched(own: Option<Value>, patch: &Value) -> Result<Value, Failure> {
    if !patch.is_object() {
        return Err(Failure::Invalid(
            "the settings must be a JSON object".into(),
        ));
    }
    let mut own = own.unwrap_or_else(|| Value::Object(Map::new()));
    let mut patch = patch.clone();
    write_out(&mut own);
    write_out(&mut patch);
    merge(&mut own, &patch);
    lower_case_hosts(&mut own);
    Ok(own)
}

/// A host name is not case sensitive: one spelling is stored, so that what is stored and what is
/// in effect never differ.
pub(crate) fn lower_case_hosts(section: &mut Value) {
    let hosts = section.get_mut("hosts").and_then(Value::as_array_mut);
    for host in hosts.into_iter().flatten() {
        if let Value::String(text) = host {
            text.make_ascii_lowercase();
        }
    }
}

/// The settings checker names the place as in the TOML file (`[integration.shop]`). Over the API
/// or MCP nobody knows that notation.
pub(crate) fn plain_place(message: String) -> String {
    let rest = |prefix: &str| message.strip_prefix(prefix).map(str::to_string);
    if let Some(rest) = rest("[defaults]: ") {
        return format!("defaults: {rest}");
    }
    let named = message.strip_prefix("[integration.");
    match named.and_then(|m| m.split_once("]: ")) {
        Some((name, rest)) => format!("integration \"{name}\": {rest}"),
        None => message,
    }
}

impl Service {
    fn sections(&self) -> Result<BTreeMap<String, Value>, Failure> {
        self.db.sections().map_err(Failure::Storage)
    }

    fn views(
        &self,
        sections: &BTreeMap<String, Value>,
        settings: &verification::Settings,
        problems: &Problems,
    ) -> Vec<Value> {
        settings
            .integrations()
            .iter()
            .map(|(name, i)| view(name, i, sections.get(name), problems, self.loaded_lists()))
            .collect()
    }

    /// The state, age and size of every loaded IP list as JSON, by name: `healthz` and the
    /// overview both show this and nothing else builds it.
    pub fn list_states(&self, now_ms: u64) -> Vec<(&'static str, Value)> {
        self.list_status(now_ms)
            .into_iter()
            .map(|l| {
                let state =
                    json!({"state": l.state, "age_hours": l.age_hours, "entries": l.entries});
                (l.name, state)
            })
            .collect()
    }

    /// The defaults, every integration and the IP lists.
    pub fn overview(&self, now_ms: u64) -> Result<Value, Failure> {
        let problems = self.problems();
        let sections = self.sections()?;
        let ip_lists: Vec<Value> = self
            .list_states(now_ms)
            .into_iter()
            .map(|(name, mut state)| {
                state["name"] = name.into();
                state
            })
            .collect();
        Ok(json!({
            "defaults": sections.get("").cloned().unwrap_or_else(|| json!({})),
            "integrations": self.views(&sections, &self.settings(), &problems),
            "ip_lists": ip_lists,
        }))
    }

    pub fn integration(&self, name: &str) -> Result<Value, Failure> {
        let problems = self.problems();
        let sections = self.sections()?;
        let settings = self.settings();
        let i = settings
            .integrations()
            .get(name)
            .ok_or_else(|| missing(name))?;
        Ok(view(
            name,
            i,
            sections.get(name),
            &problems,
            self.loaded_lists(),
        ))
    }

    /// Every value that applies where an integration says nothing itself.
    pub fn defaults(&self) -> Result<Value, Failure> {
        let own = self
            .sections()?
            .remove("")
            .unwrap_or_else(|| json!({}));
        // resolved like the values of an integration, so that there is one way to inherit
        let mut probe = own.clone();
        if let Some(map) = probe.as_object_mut() {
            map.remove("title");
        }
        let file: ConfigFile = serde_json::from_value(json!({
            "defaults": probe,
            "integration": {"probe": {"sitekey": "probe", "hosts": ["probe.example.org"]}},
        }))
        .map_err(|e| Failure::Storage(e.to_string()))?;
        let all = settings::resolve_all_with(&file, self.loaded_lists(), |_, _| Ok(()))
            .map_err(|e| Failure::Storage(e.to_string()))?;
        let mut shown = values(&all["probe"], self.loaded_lists());
        // the websites of an integration are its own; the probe only needs some to resolve
        if own.get("hosts").is_none() {
            shown["hosts"] = json!({"value": [], "from": "built_in"});
        }
        Ok(json!({"own": own, "values": shown}))
    }

    /// Every IP list the service loads, with how often it matched in the last seven days.
    pub fn ip_list_report(&self, now_ms: u64) -> Result<Value, Failure> {
        let query = StatisticsQuery {
            from: Some(now_ms.saturating_sub(7 * 24 * 3_600_000)),
            resolution: Some(verification::Resolution::Day),
            ..StatisticsQuery::default()
        };
        let statistics = self.statistics(&query, now_ms)?;
        let sum = |name: &str| -> u64 {
            statistics["integrations"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(_, i)| i["totals"][name].as_u64())
                .sum()
        };
        let lists: Vec<Value> = self
            .list_states(now_ms)
            .into_iter()
            .map(|(name, mut state)| {
                state["name"] = name.into();
                state["hits"] = sum(&format!("{name}_hit")).into();
                state["raised"] = sum(&format!("{name}_raised")).into();
                state
            })
            .collect();
        Ok(json!({"lists": lists}))
    }

    /// Fetches every list now; a list that fails keeps what it had.
    pub fn refresh_ip_lists(&self, now_ms: u64) -> Result<Value, Failure> {
        let mut failed = Vec::new();
        for source in self.list_sources() {
            if let Err(e) = ip_lists::update(self, source) {
                eprintln!("IP list {}: not updated: {e}", source.list.name());
                failed.push(source.list.name());
            }
        }
        let mut report = self.ip_list_report(now_ms)?;
        report["failed"] = json!(failed);
        Ok(report)
    }

    /// Changes one section (the empty name: the defaults). `edit` gets what is there and returns
    /// what shall be there; `answer` describes the result. Nothing is kept with `dry_run` or if
    /// anything is wrong.
    fn change(
        &self,
        name: &str,
        dry_run: bool,
        author: &Author,
        edit: impl FnOnce(Option<Value>) -> Result<(Option<Value>, SecretChange), Failure>,
        answer: impl FnOnce(&BTreeMap<String, Value>, &verification::Settings, &Problems) -> Value,
    ) -> Result<Value, Failure> {
        let mut problems = self.problems();
        let mut sections = self.sections()?;
        let mut rows = self.db.secrets().map_err(Failure::Storage)?;
        let (after, secret) = edit(sections.remove(name))?;
        match &secret {
            SecretChange::Keep => {}
            SecretChange::Set(sealed) => {
                rows.insert(name.into(), sealed.clone());
            }
            SecretChange::Remove => {
                rows.remove(name);
            }
        }
        if let Some(body) = &after {
            sections.insert(name.into(), body.clone());
        }
        let stored = Stored {
            sealer: &self.sealer,
            rows: &rows,
        };
        let (settings, new_problems) = build(
            &sections,
            &stored,
            self.loaded_lists(),
            |changed| changed == name,
            false,
        )
        .map_err(|e| Failure::Invalid(plain_place(e)))?;
        let mut answer = answer(&sections, &settings, &new_problems);
        answer["saved"] = (!dry_run).into();
        if !dry_run {
            self.db
                .save(name, after.as_ref(), &secret, author, http::now_ms())
                .map_err(Failure::Storage)?;
            self.guard.replace(settings);
            *problems = new_problems;
            drop(problems);
            for warning in self.warnings() {
                eprintln!("{warning}");
            }
        }
        Ok(answer)
    }

    fn integration_answer(
        &self,
        name: &str,
    ) -> impl FnOnce(&BTreeMap<String, Value>, &verification::Settings, &Problems) -> Value {
        move |sections, settings, problems| {
            let shown = settings
                .integrations()
                .get(name)
                .map(|i| view(name, i, sections.get(name), problems, self.loaded_lists()));
            json!({"integration": shown})
        }
    }

    /// Creates an integration or changes the fields named in `patch`. A new one without a
    /// `secret_file` gets a secret, which is part of this one answer and never shown again.
    pub fn set_integration(
        &self,
        name: &str,
        patch: &Value,
        dry_run: bool,
        author: &Author,
    ) -> Result<Value, Failure> {
        let mut made = None;
        let edit = |own: Option<Value>| {
            let new = own.is_none();
            // the empty name stands for the defaults, which have their own operation
            if new || name.is_empty() {
                check_name(name)?;
            }
            let mut body = patched(own, patch)?;
            check_title(&body)?;
            let mut change = SecretChange::Keep;
            if new && body.get("sitekey").is_none() {
                // from the name, so that the preview shows the key that is saved
                let digest = Sha256::digest(name.as_bytes());
                let suffix = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
                body["sitekey"] = format!("sk_{name}_{suffix:08x}").into();
            }
            if new && body.get("secret_file").is_none() {
                let secret = secrets::generate();
                change = SecretChange::Set(self.sealer.seal(name, &secret));
                made = Some(secret);
            }
            // a file takes over: the stored secret would only be a second one
            if !new && patch.get("secret_file").is_some_and(|f| !f.is_null()) {
                change = SecretChange::Remove;
            }
            Ok((Some(body), change))
        };
        let mut answer = self.change(
            name,
            dry_run,
            author,
            edit,
            self.integration_answer(name),
        )?;
        // a preview shows no secret: it would not be the one that gets saved
        if let Some(secret) = made.filter(|_| !dry_run) {
            answer["secret"] = secret.into();
        }
        Ok(answer)
    }

    /// Makes a new secret; the old one is no good from now on.
    pub fn rotate_secret(&self, name: &str, author: &Author) -> Result<Value, Failure> {
        let secret = secrets::generate();
        let sealed = self.sealer.seal(name, &secret);
        let edit = |own: Option<Value>| match own {
            Some(mut body) if !name.is_empty() => {
                if let Some(map) = body.as_object_mut() {
                    map.remove("secret_file");
                }
                Ok((Some(body), SecretChange::Set(sealed)))
            }
            _ => Err(missing(name)),
        };
        let mut answer = self.change(name, false, author, edit, self.integration_answer(name))?;
        answer["secret"] = secret.into();
        Ok(answer)
    }

    pub fn remove_integration(&self, name: &str, author: &Author) -> Result<Value, Failure> {
        let edit = |own: Option<Value>| match own {
            Some(_) if !name.is_empty() => Ok((None, SecretChange::Remove)),
            _ => Err(missing(name)),
        };
        self.change(
            name,
            false,
            author,
            edit,
            |_, _, _| json!({"removed": name}),
        )
    }

    /// Changes the fields named in `patch` for every integration that says nothing else.
    pub fn set_defaults(
        &self,
        patch: &Value,
        dry_run: bool,
        author: &Author,
    ) -> Result<Value, Failure> {
        let edit = |own| {
            if patch.get("title").is_some() {
                return Err(Failure::Invalid("the defaults have no title".into()));
            }
            patched(own, patch).map(|body| (Some(body), SecretChange::Keep))
        };
        self.change("", dry_run, author, edit, |sections, settings, problems| {
            json!({
                "defaults": sections.get(""),
                "integrations": self.views(sections, settings, problems),
            })
        })
    }

    /// What was changed, newest first: who, when, which way, and field by field what. Of one
    /// integration if `integration` is given.
    pub fn changes(&self, query: &ChangesQuery) -> Result<Value, Failure> {
        let limit = query.limit.unwrap_or(CHANGES_DEFAULT);
        if !(1..=CHANGES_MAX).contains(&limit) {
            return Err(Failure::Invalid(format!(
                "limit must be between 1 and {CHANGES_MAX}"
            )));
        }
        if query
            .integration
            .as_deref()
            .is_some_and(|n| n.starts_with('@'))
        {
            return Err(Failure::NotFound("there is no such integration".into()));
        }
        let rows = self
            .db
            .changes(query.integration.as_deref(), limit)
            .map_err(Failure::Storage)?;
        Ok(json!({"changes": rows.iter().map(shown_change).collect::<Vec<_>>()}))
    }

    /// Sums and history per integration. No addresses are ever part of it.
    pub fn statistics(&self, query: &StatisticsQuery, now_ms: u64) -> Result<Value, Failure> {
        match self.guard.statistics(query, now_ms) {
            Ok(statistics) => Ok(json!(statistics)),
            Err(StatisticsError::UnknownIntegration(name)) => Err(missing(&name)),
            Err(StatisticsError::Storage(message)) => Err(Failure::Storage(message)),
        }
    }
}
