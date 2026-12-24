//! Rejections broken down by website, form and step, per day (docs/rejections.md). Only a host
//! name, a form id, a reason and a number are kept: no address of a visitor, no page address.
//!
//! Host name and form id come from outside and can be forged. They are kept as short plain text,
//! and only so many per integration and day; the rest is counted together as [`OTHER`].

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// Host name or form id that is not kept by itself. No host name and no form id looks like this.
pub const OTHER: &str = "*";
/// Distinct host names kept per integration and day.
const HOSTS_PER_DAY: usize = 50;
/// Distinct form ids kept per integration and day.
const FORMS_PER_DAY: usize = 20;
const HOST_MAX: usize = 100;
const FORM_MAX: usize = 40;
/// Distinct rows held in memory between two writes; beyond that, new names are not told apart.
const PENDING_MAX: usize = 2_000;

/// Where in the flow the visitor was turned away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RejectionStep {
    /// The check was started (task or solution): nothing has been submitted.
    Check,
    /// A form was submitted and the operator's server asked about it.
    Submit,
}

impl RejectionStep {
    /// The name a host can store, `check` or `submit`.
    pub fn key(self) -> &'static str {
        match self {
            RejectionStep::Check => "check",
            RejectionStep::Submit => "submit",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [RejectionStep::Check, RejectionStep::Submit]
            .into_iter()
            .find(|step| step.key() == key)
    }
}

/// How often one integration turned visitors away on one day, for one website, form, step and
/// reason. Rows that agree in everything but the number add up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RejectedCount {
    pub integration: String,
    /// Start of the day (UTC), milliseconds since 1970.
    pub day: u64,
    /// Empty: no web page named itself. [`OTHER`]: not kept by itself.
    pub hostname: String,
    /// Empty: the form has no id. [`OTHER`]: not kept by itself.
    pub form: String,
    pub step: RejectionStep,
    /// A code of [`crate::NAMES`].
    pub reason: String,
    pub count: u64,
}

/// What a host knows about a submission from its own request. It counts only where the token does
/// not say it, which is how most bots arrive: without one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Submission<'a> {
    /// The `Origin` header of the request that submitted the form.
    pub origin: Option<&'a str>,
    pub form: Option<&'a str>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RejectionQuery {
    /// One integration, or all.
    pub integration: Option<String>,
    /// Milliseconds since 1970; the default is 30 days back.
    pub from: Option<u64>,
    pub to: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Rejections {
    pub from: u64,
    pub to: u64,
    /// Oldest day first.
    pub rows: Vec<RejectedCount>,
    /// The text of every reason that appears above.
    pub names: BTreeMap<&'static str, &'static crate::Name>,
}

/// The host name of an `Origin` header as it is kept: empty if no web page named itself, [`OTHER`]
/// for anything that is not a short, plain host name (an IP address included).
pub(crate) fn clean_origin(origin: Option<&str>) -> String {
    let rest = origin.and_then(|o| {
        o.strip_prefix("https://")
            .or_else(|| o.strip_prefix("http://"))
    });
    let Some(rest) = rest else {
        return String::new();
    };
    let (host, port) = rest.split_once(':').unwrap_or((rest, ""));
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-._".contains(&b);
    if rest.is_empty() {
        String::new()
    } else if host.is_empty()
        || host.len() > HOST_MAX
        || !host.bytes().all(plain)
        || !port.bytes().all(|b| b.is_ascii_digit())
        || host.parse::<IpAddr>().is_ok()
    {
        OTHER.into()
    } else {
        host
    }
}

/// A form id is up to 40 letters, digits, `-` and `_`; anything else is no id.
pub(crate) fn clean_form(form: &str) -> &str {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_".contains(&b);
    if form.len() <= FORM_MAX && form.bytes().all(plain) {
        form
    } else {
        ""
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    day: u64,
    integration: String,
    hostname: String,
    form: String,
    step: RejectionStep,
    reason: String,
}

impl Key {
    fn of(row: &RejectedCount) -> Self {
        Key {
            day: row.day,
            integration: row.integration.clone(),
            hostname: row.hostname.clone(),
            form: row.form.clone(),
            step: row.step,
            reason: row.reason.clone(),
        }
    }
}

impl From<Key> for RejectedCount {
    fn from(k: Key) -> Self {
        RejectedCount {
            integration: k.integration,
            day: k.day,
            hostname: k.hostname,
            form: k.form,
            step: k.step,
            reason: k.reason,
            count: 0,
        }
    }
}

/// Rows with equal keys added up, oldest day first.
#[derive(Debug, Default)]
pub(crate) struct Tally(BTreeMap<Key, u64>);

impl Tally {
    /// Counts in memory: once it is full, new host names and form ids are not told apart.
    pub(crate) fn add(&mut self, mut row: RejectedCount) {
        if self.0.len() >= PENDING_MAX && !self.0.contains_key(&Key::of(&row)) {
            for name in [&mut row.hostname, &mut row.form] {
                if !name.is_empty() {
                    *name = OTHER.into();
                }
            }
        }
        self.add_all(row);
    }

    /// Adds up without that limit, for rows that were stored already.
    pub(crate) fn add_all(&mut self, row: RejectedCount) {
        *self.0.entry(Key::of(&row)).or_default() += row.count;
    }

    /// First and last day that have rows.
    pub(crate) fn days(&self) -> Option<(u64, u64)> {
        Some((
            self.0.keys().next()?.day,
            self.0.keys().next_back()?.day,
        ))
    }

    pub(crate) fn rows(&self) -> Vec<RejectedCount> {
        self.0
            .iter()
            .map(|(key, &count)| RejectedCount {
                count,
                ..key.clone().into()
            })
            .collect()
    }

    /// The rows to write: a host name or form id that would be one too many for its integration
    /// and day, next to those `stored` already, becomes [`OTHER`].
    pub(crate) fn limited(&self, stored: &[RejectedCount]) -> Vec<RejectedCount> {
        type Known = BTreeMap<(String, u64), BTreeSet<String>>;
        let mut hosts = Known::new();
        let mut forms = Known::new();
        let kept = |name: &str| !name.is_empty() && name != OTHER;
        for r in stored {
            let of = (r.integration.clone(), r.day);
            if kept(&r.hostname) {
                hosts
                    .entry(of.clone())
                    .or_default()
                    .insert(r.hostname.clone());
            }
            if kept(&r.form) {
                forms.entry(of).or_default().insert(r.form.clone());
            }
        }
        let limit = |known: &mut Known, row: &RejectedCount, name: &str, max: usize| {
            if !kept(name) {
                return name.to_string();
            }
            let names = known
                .entry((row.integration.clone(), row.day))
                .or_default();
            if names.contains(name) || names.len() < max {
                names.insert(name.into());
                name.into()
            } else {
                OTHER.to_string()
            }
        };
        let mut out = Tally::default();
        for mut row in self.rows() {
            row.hostname = limit(&mut hosts, &row, &row.hostname, HOSTS_PER_DAY);
            row.form = limit(&mut forms, &row, &row.form, FORMS_PER_DAY);
            out.add_all(row);
        }
        out.rows()
    }
}
