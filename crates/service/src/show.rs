//! `torwache show <integration>`: for each value, what applies and where it comes from.

use std::fmt::{Display, Write};
use std::path::Path;

use verification::settings::{IpList, Level, Mode, Setting, Signal};

/// Collect all rows first: the columns depend on the longest entry.
struct Table(Vec<[String; 3]>);

fn level_name(level: Level) -> &'static str {
    match level {
        Level::BuiltIn => "built-in",
        Level::Defaults => "defaults",
        Level::Integration => "integration",
    }
}

impl Table {
    fn row(&mut self, field: &str, value: impl Display, from: impl Display) {
        self.0
            .push([field.into(), value.to_string(), from.to_string()]);
    }

    fn field<T>(&mut self, field: &str, value: impl Display, s: &Setting<T>) {
        self.row(field, value, level_name(s.level));
    }

    fn text(&self) -> String {
        let width = |column: usize| {
            let lengths = self.0.iter().map(|r| r[column].chars().count());
            lengths.max().unwrap_or_default()
        };
        let (field_width, value_width) = (width(0), width(1));
        let mut text = String::new();
        for [field, value, from] in &self.0 {
            let _ = writeln!(text, "{field:<field_width$}  {value:<value_width$}  {from}");
        }
        text
    }

    fn signal(&mut self, field: &str, s: &Signal) {
        let bits = s.extra_bits;
        match s.mode.value {
            Mode::Off => self.field(field, "off", &s.mode),
            Mode::Count => self.field(field, "count", &s.mode),
            Mode::Raise => {
                self.field(field, format_args!("raise (+{})", bits.value), &s.mode);
                if ![Level::BuiltIn, s.mode.level].contains(&bits.level) {
                    self.field(&format!("{field}.extra_bits"), bits.value, &bits);
                }
            }
        }
    }
}

fn on(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn join(all: impl Iterator<Item = String>) -> String {
    let all: Vec<String> = all.collect();
    if all.is_empty() {
        "none".into()
    } else {
        all.join(", ")
    }
}

pub fn show(path: &Path, name: &str, loaded: &[IpList]) -> Result<String, String> {
    let all = crate::integrations(path, loaded)?;
    let i = all.get(name).ok_or_else(|| {
        let names: Vec<&str> = all.keys().map(String::as_str).collect();
        format!(
            "there is no integration \"{name}\". Available: {}",
            names.join(", ")
        )
    })?;

    let mut t = Table(Vec::new());
    t.row(&format!("integration {name}"), "value", "from");
    t.field("active", on(i.active.value), &i.active);
    t.field("hosts", i.hosts.value.join(", "), &i.hosts);

    // A combined row only if all of its values come from the same level.
    let (age_on, ms) = (i.min_age_on, i.min_age_ms);
    let seconds = format!("{} s", ms.value as f64 / 1000.0);
    if age_on.level == ms.level {
        let value = format!("{}, {seconds}", on(age_on.value));
        t.field("min_age", value, &age_on);
    } else {
        t.field("min_age.mode", on(age_on.value), &age_on);
        t.field("min_age.seconds", seconds, &ms);
    }

    t.field(
        "pow",
        format_args!("{} bits", i.pow_bits.value),
        &i.pow_bits,
    );

    let (rate_on, window, raise, reject) = (i.rate_on, i.window_s, i.raise_at, i.reject_at);
    if [window.level, raise.level, reject.level] == [rate_on.level; 3] {
        let value = format!(
            "{}, {} / {} per {} s",
            on(rate_on.value),
            raise.value,
            reject.value,
            window.value
        );
        t.field("rate", value, &rate_on);
    } else {
        t.field("rate.mode", on(rate_on.value), &rate_on);
        t.field("rate.window_s", window.value, &window);
        t.field("rate.raise_at", raise.value, &raise);
        t.field("rate.reject_at", reject.value, &reject);
    }

    t.signal("automation", &i.automation);
    for (field, list, signal) in [
        ("ip_lists.tor", IpList::Tor, &i.tor),
        (
            "ip_lists.spamhaus_drop",
            IpList::SpamhausDrop,
            &i.spamhaus_drop,
        ),
        ("ip_lists.datacenter", IpList::Datacenter, &i.datacenter),
    ] {
        if loaded.contains(&list) {
            t.signal(field, signal);
        } else {
            // the level "defaults" otherwise stands for an entry that is not in the file
            t.field(field, "off (not loaded)", &signal.mode);
        }
    }

    let networks = i.exempt_ips.value.iter();
    t.field(
        "exempt_ips",
        join(networks.map(|n| format!("{}/{}", n.address, n.prefix))),
        &i.exempt_ips,
    );
    Ok(t.text())
}
