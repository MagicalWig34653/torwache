//! What an operator does with a running service: integrations, defaults and statistics. The
//! management API and MCP both call these, so both behave alike.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use verification::settings::{Integration, IpList, Level, Mode, Setting, Signal};

use crate::db::{DAY_MS, Resolution};
use crate::{Problems, Service, build};

#[derive(Debug)]
pub enum Failure {
    NotFound(String),
    /// The request is wrong; nothing was changed.
    Invalid(String),
    /// The database failed.
    Storage(String),
}

impl Failure {
    pub fn message(&self) -> &str {
        match self {
            Failure::NotFound(m) | Failure::Invalid(m) | Failure::Storage(m) => m,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct StatisticsQuery {
    pub integration: Option<String>,
    /// Milliseconds since 1970; the default is one day back, or 30 days for `day`.
    pub from: Option<u64>,
    pub to: Option<u64>,
    pub resolution: Option<Resolution>,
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
    let problem = problems.get(name);
    let state = match (problem, i.active.value, i.weakened()) {
        (Some(_), ..) => "secret_missing",
        (None, false, _) => "off",
        (None, true, true) => "weakened",
        (None, true, false) => "ok",
    };
    let mut shown = json!({
        "name": name,
        "state": state,
        "sitekey": i.sitekey,
        "secret_file": i.secret_file,
        "values": values(i, loaded),
        "own": own,
    });
    if let Some(problem) = problem {
        shown["problem"] = problem.as_str().into();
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
    Ok(own)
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

    /// The defaults, every integration and the IP lists.
    pub fn overview(&self, now_ms: u64) -> Result<Value, Failure> {
        let problems = self.problems();
        let sections = self.sections()?;
        let ip_lists: Vec<Value> = self
            .list_status(now_ms)
            .into_iter()
            .map(|l| {
                json!({"name": l.name, "state": l.state, "age_hours": l.age_hours,
                       "entries": l.entries})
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

    /// Changes one section (the empty name: the defaults). `edit` gets what is there and returns
    /// what shall be there; `answer` describes the result. Nothing is kept with `dry_run` or if
    /// anything is wrong.
    fn change(
        &self,
        name: &str,
        dry_run: bool,
        edit: impl FnOnce(Option<Value>) -> Result<Option<Value>, Failure>,
        answer: impl FnOnce(&BTreeMap<String, Value>, &verification::Settings, &Problems) -> Value,
    ) -> Result<Value, Failure> {
        let mut problems = self.problems();
        let mut sections = self.sections()?;
        let after = edit(sections.remove(name))?;
        if let Some(body) = &after {
            sections.insert(name.into(), body.clone());
        }
        let (settings, new_problems) =
            build(&sections, self.loaded_lists(), |changed| changed == name)
                .map_err(Failure::Invalid)?;
        let mut answer = answer(&sections, &settings, &new_problems);
        answer["saved"] = (!dry_run).into();
        if !dry_run {
            self.db
                .save(name, after.as_ref())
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

    /// Creates an integration or changes the fields named in `patch`.
    pub fn set_integration(
        &self,
        name: &str,
        patch: &Value,
        dry_run: bool,
    ) -> Result<Value, Failure> {
        let edit = |own: Option<Value>| {
            let new = own.is_none();
            // the empty name stands for the defaults, which have their own operation
            if new || name.is_empty() {
                check_name(name)?;
            }
            let mut body = patched(own, patch)?;
            if new && body.get("sitekey").is_none() {
                // from the name, so that the preview shows the key that is saved
                let digest = Sha256::digest(name.as_bytes());
                let suffix = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
                body["sitekey"] = format!("sk_{name}_{suffix:08x}").into();
            }
            Ok(Some(body))
        };
        self.change(name, dry_run, edit, |sections, settings, problems| {
            let shown = settings
                .integrations()
                .get(name)
                .map(|i| view(name, i, sections.get(name), problems, self.loaded_lists()));
            json!({"integration": shown})
        })
    }

    pub fn remove_integration(&self, name: &str) -> Result<Value, Failure> {
        let edit = |own: Option<Value>| match own {
            Some(_) if !name.is_empty() => Ok(None),
            _ => Err(missing(name)),
        };
        self.change(name, false, edit, |_, _, _| json!({"removed": name}))
    }

    /// Changes the fields named in `patch` for every integration that says nothing else.
    pub fn set_defaults(&self, patch: &Value, dry_run: bool) -> Result<Value, Failure> {
        let edit = |own| patched(own, patch).map(Some);
        self.change("", dry_run, edit, |sections, settings, problems| {
            json!({
                "defaults": sections.get(""),
                "integrations": self.views(sections, settings, problems),
            })
        })
    }

    /// Sums and history per integration. No addresses are ever part of it.
    pub fn statistics(&self, query: &StatisticsQuery, now_ms: u64) -> Result<Value, Failure> {
        let resolution = query.resolution.unwrap_or(Resolution::Hour);
        let back = match resolution {
            Resolution::Hour => DAY_MS,
            Resolution::Day => 30 * DAY_MS,
        };
        let from = query.from.unwrap_or(now_ms.saturating_sub(back));
        let from = from - from % resolution.width_ms();
        let to = query.to.unwrap_or(now_ms + 1);
        self.guard.flush().map_err(Failure::Storage)?;
        let numbers = self
            .db
            .numbers(from, to, resolution)
            .map_err(Failure::Storage)?;

        #[derive(Default)]
        struct Sums {
            totals: BTreeMap<String, u64>,
            series: BTreeMap<u64, BTreeMap<String, u64>>,
        }
        let wanted = |name: &str| query.integration.as_deref().is_none_or(|w| w == name);
        let settings = self.settings();
        let mut all: BTreeMap<String, Sums> = settings
            .integrations()
            .keys()
            .filter(|name| wanted(name))
            .map(|name| (name.clone(), Sums::default()))
            .collect();
        // "-" stands for requests that name no integration
        for n in numbers
            .into_iter()
            .filter(|n| n.integration != "-" && wanted(&n.integration))
        {
            let sums = all.entry(n.integration).or_default();
            *sums.totals.entry(n.name.clone()).or_default() += n.count;
            sums.series
                .entry(n.time_ms)
                .or_default()
                .insert(n.name, n.count);
        }
        if all.is_empty()
            && let Some(name) = &query.integration
        {
            return Err(missing(name));
        }
        let integrations: Map<String, Value> = all
            .into_iter()
            .map(|(name, sums)| {
                let series: Vec<Value> = sums
                    .series
                    .into_iter()
                    .map(|(time, counts)| json!({"time": time, "counts": counts}))
                    .collect();
                let mut shown = json!({"totals": sums.totals, "series": series});
                match settings.integrations().get(&name) {
                    Some(i) => shown["active"] = i.active.value.into(),
                    None => shown["removed"] = true.into(),
                }
                (name, shown)
            })
            .collect();
        Ok(json!({
            "from": from,
            "to": to,
            "resolution": resolution,
            "integrations": integrations,
        }))
    }
}
