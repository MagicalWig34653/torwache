//! Statistics per integration with history (KONZEPT.md section 15): numbers only, never an
//! address. The core counts and sums; the host only keeps rows in its [`crate::Store`].

use crate::names::{Kind, NAMES};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const HOUR_MS: u64 = 3_600_000;
pub const DAY_MS: u64 = 24 * HOUR_MS;

/// Width of one time slot of the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resolution {
    Hour,
    Day,
}

impl Resolution {
    pub const ALL: [Resolution; 2] = [Resolution::Hour, Resolution::Day];

    pub fn width_ms(self) -> u64 {
        match self {
            Resolution::Hour => HOUR_MS,
            Resolution::Day => DAY_MS,
        }
    }

    /// How long slots are kept: by hour 14 days, by day 13 months.
    pub fn kept_ms(self) -> u64 {
        match self {
            Resolution::Hour => 14 * DAY_MS,
            Resolution::Day => 396 * DAY_MS,
        }
    }

    /// The name a host can store, `hour` or `day`.
    pub fn key(self) -> &'static str {
        match self {
            Resolution::Hour => "hour",
            Resolution::Day => "day",
        }
    }

    /// Start of the slot that contains `time_ms`.
    pub fn slot(self, time_ms: u64) -> u64 {
        time_ms - time_ms % self.width_ms()
    }
}

/// How often something happened to one integration within one slot. Rows with the same
/// integration, name, resolution and time add up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Count {
    pub integration: String,
    pub name: String,
    pub resolution: Resolution,
    /// Start of the slot.
    pub time_ms: u64,
    pub count: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatisticsQuery {
    /// One integration, or all.
    pub integration: Option<String>,
    /// Milliseconds since 1970; the default is one day back, or 30 days for `day`.
    pub from: Option<u64>,
    pub to: Option<u64>,
    pub resolution: Option<Resolution>,
}

#[derive(Debug, Serialize)]
pub struct Statistics {
    pub from: u64,
    pub to: u64,
    pub resolution: Resolution,
    pub integrations: BTreeMap<String, IntegrationStatistics>,
    /// The text of every name that appears below, so that a screen shows no codes.
    pub names: BTreeMap<&'static str, &'static crate::Name>,
}

#[derive(Debug, Default, Serialize)]
pub struct IntegrationStatistics {
    /// Checks that let the visitor through, switched-off ways included.
    pub passed: u64,
    /// Checks that turned the visitor away, for any reason.
    pub rejected: u64,
    /// Every count by name (codes of section 3 and the counters of the signals).
    pub totals: BTreeMap<String, u64>,
    /// Oldest first; slots without anything are left out.
    pub series: Vec<Slot>,
    /// `None` for an integration that no longer exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// Unusually many challenges lately, over all addresses together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surge: Option<Surge>,
}

/// Far more challenges than usual, within one hour or spread over a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Surge {
    /// Start of the window.
    pub time: u64,
    /// Width of the window: 1 or 24.
    pub hours: u64,
    pub challenges: u64,
    /// What an ordinary day has, the median over the last days: its busiest hour for a window
    /// of one hour, all its challenges for a window of a day.
    pub usual: u64,
}

/// An hour below this is never a surge: small forms jump from 2 to 20 on any day.
const HOUR_FLOOR: u64 = 100;
/// The same for 24 hours together.
const DAY_FLOOR: u64 = 300;
/// A surge is at least this many times the usual value.
const SURGE_FACTOR: u64 = 3;
/// Days the usual value is taken from. A wave that lasts more than half of them becomes usual.
const SURGE_DAYS: u64 = 7;
/// History needed to judge the last 24 hours, which covers this and the last hour.
pub(crate) const SURGE_LOOKBACK_MS: u64 = (SURGE_DAYS + 1) * DAY_MS;

/// From the hourly rows: per integration the larger surge of this and the last hour, else one of
/// the last 24 hours, which shows a sender that stays below the hourly floor. Without a full day
/// of history before the window there is nothing to compare with.
pub(crate) fn surges(counts: &[Count], now_ms: u64) -> BTreeMap<String, Surge> {
    let mut hours: BTreeMap<&str, BTreeMap<u64, u64>> = BTreeMap::new();
    for c in counts.iter().filter(|c| c.name == "challenge") {
        *hours
            .entry(&c.integration)
            .or_default()
            .entry(c.time_ms)
            .or_default() += c.count;
    }
    let now_hour = Resolution::Hour.slot(now_ms);
    hours
        .into_iter()
        .filter_map(|(name, hours)| {
            let first = *hours.keys().next()?;
            [now_hour.saturating_sub(HOUR_MS), now_hour]
                .into_iter()
                .filter_map(|time| surge_at(&hours, first, time, 1))
                .max_by_key(|s| s.challenges)
                .or_else(|| surge_at(&hours, first, now_hour.saturating_sub(23 * HOUR_MS), 24))
                .map(|s| (name.to_string(), s))
        })
        .collect()
}

/// The window of `width` hours from `time` on, against the same before it.
fn surge_at(hours: &BTreeMap<u64, u64>, first: u64, time: u64, width: u64) -> Option<Surge> {
    let challenges = hours.range(time..time + width * HOUR_MS).map(|(_, &n)| n);
    let challenges: u64 = challenges.sum();
    let floor = if width == 1 { HOUR_FLOOR } else { DAY_FLOOR };
    let days = (time.saturating_sub(first) / DAY_MS).min(SURGE_DAYS);
    if days == 0 || challenges < floor {
        return None;
    }
    let mut usual: Vec<u64> = (0..days)
        .map(|day| {
            let end = time - day * DAY_MS;
            let of_day = hours
                .range(end.saturating_sub(DAY_MS)..end)
                .map(|(_, &n)| n);
            if width == 1 {
                of_day.max().unwrap_or(0)
            } else {
                of_day.sum()
            }
        })
        .collect();
    usual.sort_unstable();
    let usual = usual[usual.len() / 2];
    (challenges >= usual.saturating_mul(SURGE_FACTOR)).then_some(Surge {
        time,
        hours: width,
        challenges,
        usual,
    })
}

#[derive(Debug, Default, Serialize)]
pub struct Slot {
    pub time: u64,
    pub passed: u64,
    pub rejected: u64,
    pub counts: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatisticsError {
    UnknownIntegration(String),
    Storage(String),
}

impl std::fmt::Display for StatisticsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StatisticsError::UnknownIntegration(name) => {
                write!(f, "there is no integration \"{name}\"")
            }
            StatisticsError::Storage(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for StatisticsError {}

/// Passed and rejected among `counts`. Rejected is every reason there is, also the ones given
/// before the operator's server asks (too early, wrong solution, foreign page), so that the sum
/// matches the reasons shown next to it.
fn verdicts(counts: &BTreeMap<String, u64>) -> (u64, u64) {
    let of = |kind: Kind| {
        NAMES
            .iter()
            .filter(|n| n.kind == kind)
            .filter_map(|n| counts.get(n.code))
            .sum()
    };
    (of(Kind::Passed), of(Kind::Rejected))
}

/// The time span of a query, `from` at the start of a slot.
pub(crate) fn span(query: &StatisticsQuery, now_ms: u64) -> (Resolution, u64, u64) {
    let resolution = query.resolution.unwrap_or(Resolution::Hour);
    let back = match resolution {
        Resolution::Hour => DAY_MS,
        Resolution::Day => 30 * DAY_MS,
    };
    let from = resolution.slot(query.from.unwrap_or(now_ms.saturating_sub(back)));
    (resolution, from, query.to.unwrap_or(now_ms + 1))
}

/// Sums the rows per integration. `active` names every integration that exists, with its
/// switch; `"-"` (requests that name no integration) is left out.
pub(crate) fn sum(
    counts: Vec<Count>,
    active: &BTreeMap<String, bool>,
    wanted: Option<&str>,
) -> Result<BTreeMap<String, IntegrationStatistics>, StatisticsError> {
    let is_wanted = |name: &str| wanted.is_none_or(|w| w == name);
    if let Some(name) = wanted
        && !active.contains_key(name)
        && !counts.iter().any(|c| c.integration == name)
    {
        return Err(StatisticsError::UnknownIntegration(name.into()));
    }
    let mut slots: BTreeMap<String, BTreeMap<u64, Slot>> = active
        .keys()
        .filter(|name| is_wanted(name))
        .map(|name| (name.clone(), BTreeMap::new()))
        .collect();
    for c in counts
        .into_iter()
        .filter(|c| c.integration != "-" && is_wanted(&c.integration))
    {
        let slot = slots
            .entry(c.integration)
            .or_default()
            .entry(c.time_ms)
            .or_insert_with(|| Slot {
                time: c.time_ms,
                ..Slot::default()
            });
        *slot.counts.entry(c.name).or_default() += c.count;
    }
    Ok(slots
        .into_iter()
        .map(|(name, slots)| {
            let mut shown = IntegrationStatistics {
                active: active.get(&name).copied(),
                removed: !active.contains_key(&name),
                ..IntegrationStatistics::default()
            };
            for mut slot in slots.into_values() {
                (slot.passed, slot.rejected) = verdicts(&slot.counts);
                shown.passed += slot.passed;
                shown.rejected += slot.rejected;
                for (what, count) in &slot.counts {
                    *shown.totals.entry(what.clone()).or_default() += count;
                }
                shown.series.push(slot);
            }
            (name, shown)
        })
        .collect())
}
