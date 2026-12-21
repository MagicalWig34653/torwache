//! The fixed codes of everything the core counts, with the German text a person reads. A
//! screen or a mail shows `text_de` and never the code; the code is for API and MCP.

use serde::Serialize;

/// What a number says about a visitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A step of the flow: challenge, solution, check.
    Step,
    /// The visitor got through.
    Passed,
    /// The visitor was turned away, with this reason.
    Rejected,
    /// A signal: the visitor got through, maybe with a harder task.
    Signal,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Name {
    /// Fixed; never renamed once released.
    pub code: &'static str,
    pub kind: Kind,
    /// German, for people.
    pub text_de: &'static str,
}

const fn name(code: &'static str, kind: Kind, text_de: &'static str) -> Name {
    Name {
        code,
        kind,
        text_de,
    }
}

use Kind::{Passed, Rejected, Signal, Step};

/// Every name the core counts. `tests/names.rs` fails for a counter that is missing here.
pub const NAMES: &[Name] = &[
    name("challenge", Step, "Aufgaben ausgegeben"),
    name("solved", Step, "Aufgaben gelöst"),
    name("verification", Step, "Prüfungen durch den Server"),
    name("ok", Passed, "Prüfung bestanden"),
    name(
        "unchecked",
        Passed,
        "Ohne Prüfung durchgelassen (Schutz ausgeschaltet)",
    ),
    name("expired", Rejected, "Aufgabe oder Token abgelaufen"),
    name("used", Rejected, "Token schon einmal verwendet"),
    name("bad_signature", Rejected, "Token gefälscht oder beschädigt"),
    name("wrong_action", Rejected, "Token für eine andere Aktion"),
    name("bad_secret", Rejected, "Falsches Secret des Servers"),
    name(
        "before_start",
        Rejected,
        "Aufgabe aus der Zeit vor dem letzten Start",
    ),
    name("too_early", Rejected, "Aufgabe zu früh gelöst"),
    name("bad_solution", Rejected, "Falsche Lösung der Aufgabe"),
    name(
        "unavailable",
        Rejected,
        "Prüfung nicht möglich, Speicher nicht verfügbar",
    ),
    name(
        "bad_origin",
        Rejected,
        "Anfrage von einer nicht eingetragenen Seite",
    ),
    name(
        "rate_limited",
        Rejected,
        "Zu viele Aufgaben von einer Adresse",
    ),
    name(
        "rate_raised",
        Signal,
        "Aufgabe erschwert wegen vieler Anfragen",
    ),
    name("automation_hit", Signal, "Automatisierter Browser erkannt"),
    name(
        "automation_raised",
        Signal,
        "Aufgabe erschwert wegen automatisiertem Browser",
    ),
    name(
        "tor_hit",
        Signal,
        "Aufgabe für eine Adresse aus dem Tor-Netz",
    ),
    name("tor_raised", Signal, "Aufgabe erschwert (Tor-Netz)"),
    name(
        "tor_solve_hit",
        Signal,
        "Lösung von einer Adresse aus dem Tor-Netz",
    ),
    name(
        "spamhaus_drop_hit",
        Signal,
        "Aufgabe für eine Adresse der Spamhaus-DROP-Liste",
    ),
    name(
        "spamhaus_drop_raised",
        Signal,
        "Aufgabe erschwert (Spamhaus-DROP-Liste)",
    ),
    name(
        "spamhaus_drop_solve_hit",
        Signal,
        "Lösung von einer Adresse der Spamhaus-DROP-Liste",
    ),
    name(
        "datacenter_hit",
        Signal,
        "Aufgabe für eine Adresse aus einem Rechenzentrum",
    ),
    name(
        "datacenter_raised",
        Signal,
        "Aufgabe erschwert (Rechenzentrum)",
    ),
    name(
        "datacenter_solve_hit",
        Signal,
        "Lösung von einer Adresse aus einem Rechenzentrum",
    ),
];

/// The entry of a code, `None` for a code the core does not know.
pub fn describe(code: &str) -> Option<&'static Name> {
    NAMES.iter().find(|name| name.code == code)
}
