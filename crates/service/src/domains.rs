//! External domains: the operator or a customer reaches torwache under an own address
//! (`check.customer.example`) by CNAME or A/AAAA. A domain is served only after the DNS check
//! passed. TLS is done by the reverse proxy in front.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::{Value, json};
use verification::settings::is_host_name;

use crate::dns::{DnsError, Record, RecordKind, Resolver};
use crate::manage::Failure;
use crate::{Dns, Service};

const MAX_CHAIN: usize = 8;

/// What the DNS of a domain has to lead to: this server.
pub struct Target {
    host: Option<String>,
    ips: Vec<IpAddr>,
}

pub struct NeededRecord {
    pub kind: &'static str,
    pub name: String,
    pub value: String,
    /// `Some("CNAME")` for A and AAAA when a CNAME is the first choice.
    pub alternative_to: Option<&'static str>,
}

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub passed: bool,
    pub cname_chain: Vec<String>,
    pub a: Vec<Ipv4Addr>,
    pub aaaa: Vec<Ipv6Addr>,
    /// German, for the operator.
    pub problems: Vec<String>,
    pub notes: Vec<String>,
    /// The DNS server could not be asked: nothing is known about the domain.
    pub inconclusive: bool,
}

impl Target {
    pub fn new(host: Option<String>, ips: Vec<IpAddr>) -> Self {
        Self {
            host: host.map(|h| h.to_ascii_lowercase()),
            ips,
        }
    }

    pub fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    pub fn ips(&self) -> &[IpAddr] {
        &self.ips
    }

    pub fn records(&self, domain: &str) -> Vec<NeededRecord> {
        let mut all = Vec::new();
        // the server's own name needs no CNAME to itself
        if let Some(host) = self.host.as_ref().filter(|h| *h != domain) {
            all.push(NeededRecord {
                kind: "CNAME",
                name: domain.into(),
                value: host.clone(),
                alternative_to: None,
            });
        }
        let alternative_to = self.host.as_ref().filter(|h| *h != domain).map(|_| "CNAME");
        for ip in &self.ips {
            all.push(NeededRecord {
                kind: if ip.is_ipv4() { "A" } else { "AAAA" },
                name: domain.into(),
                value: ip.to_string(),
                alternative_to,
            });
        }
        all
    }
}

fn join<T: ToString>(items: &[T]) -> String {
    items
        .iter()
        .map(T::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The addresses at the end of a lookup, and the CNAME records on the way.
fn split(
    records: &[Record],
) -> (
    BTreeMap<String, String>,
    BTreeSet<Ipv4Addr>,
    BTreeSet<Ipv6Addr>,
) {
    let mut chain = BTreeMap::new();
    let (mut a, mut aaaa) = (BTreeSet::new(), BTreeSet::new());
    for record in records {
        match record {
            Record::Cname { from, to } => {
                chain.insert(from.to_ascii_lowercase(), to.to_ascii_lowercase());
            }
            Record::A(ip) => {
                a.insert(*ip);
            }
            Record::Aaaa(ip) => {
                aaaa.insert(*ip);
            }
        }
    }
    (chain, a, aaaa)
}

/// The addresses of this server: the configured ones and those of its host name.
///
/// The last element is why the A and the AAAA lookup of the server's own host name did not work,
/// if they did not. A failed one means that the addresses of that family may be incomplete.
fn expected(
    resolver: &dyn Resolver,
    target: &Target,
) -> (Vec<Ipv4Addr>, Vec<Ipv6Addr>, [Option<DnsError>; 2]) {
    let mut errors = [None, None];
    let (mut v4, mut v6) = (BTreeSet::new(), BTreeSet::new());
    for ip in &target.ips {
        match ip.to_canonical() {
            IpAddr::V4(ip) => v4.insert(ip),
            IpAddr::V6(ip) => v6.insert(ip),
        };
    }
    if let Some(host) = &target.host {
        for (kind, error) in [RecordKind::A, RecordKind::Aaaa]
            .into_iter()
            .zip(&mut errors)
        {
            match resolver.lookup(host, kind) {
                Ok(records) => {
                    let (_, a, aaaa) = split(&records);
                    v4.extend(a);
                    v6.extend(aaaa);
                }
                Err(e) => *error = Some(e),
            }
        }
    }
    (v4.into_iter().collect(), v6.into_iter().collect(), errors)
}

/// A CNAME that leads elsewhere: the A and AAAA records at its end belong to that target and cannot
/// be changed by whoever set the CNAME, so the one sentence is about the CNAME.
fn cname_problem(
    report: &Report,
    target: &Target,
    want4: &[Ipv4Addr],
    want6: &[Ipv6Addr],
    [failed4, failed6]: [Option<&str>; 2],
) -> String {
    let mut reasons = Vec::new();
    // an address the failed server lookup may not have delivered is not called wrong
    let wrong4: Vec<_> = report
        .a
        .iter()
        .filter(|ip| failed4.is_none() && !want4.contains(ip))
        .collect();
    if !wrong4.is_empty() {
        reasons.push(if want4.is_empty() {
            format!(
                "Das Ziel hat die IPv4-Adresse {}, dieser Server hat keine.",
                join(&wrong4)
            )
        } else {
            format!(
                "Über IPv4 führt er zu {} statt zu {}.",
                join(&wrong4),
                join(want4)
            )
        });
    }
    if report.a.is_empty() && !want4.is_empty() {
        reasons.push("Das Ziel hat keine IPv4-Adresse.".to_string());
    }
    let wrong6: Vec<_> = report
        .aaaa
        .iter()
        .filter(|ip| failed6.is_none() && !want6.contains(ip))
        .collect();
    if !wrong6.is_empty() {
        reasons.push(if want6.is_empty() {
            format!(
                "Das Ziel hat die IPv6-Adresse {}, dieser Server hat keine.",
                join(&wrong6)
            )
        } else {
            format!(
                "Über IPv6 führt er zu {} statt zu {}.",
                join(&wrong6),
                join(want6)
            )
        });
    }
    let fix = match target.host() {
        Some(host) => format!("Ändere den CNAME auf {host}."),
        None => {
            let a = want4.first().map(|ip| format!("einen A-Eintrag auf {ip}"));
            let aaaa = want6
                .first()
                .map(|ip| format!("einen AAAA-Eintrag auf {ip}"));
            let records: Vec<_> = a.into_iter().chain(aaaa).collect();
            format!(
                "Entferne den CNAME und lege stattdessen {} an.",
                records.join(" und ")
            )
        }
    };
    format!(
        "Der CNAME von {} passt nicht zu diesem Server ({}). {} {fix}",
        report.cname_chain[0],
        report.cname_chain.join(" → "),
        reasons.join(" ")
    )
}

/// Follows the DNS of `domain` and compares it with this server. Nothing else is looked at.
pub fn check(resolver: &dyn Resolver, domain: &str, target: &Target) -> Report {
    let mut report = Report::default();
    let (want4, want6, errors) = expected(resolver, target);
    let [failed4, failed6] = errors.each_ref().map(|e| match e {
        Some(DnsError::Failed(why)) => Some(why.as_str()),
        _ => None,
    });
    if want4.is_empty() && want6.is_empty() {
        // an unreachable name server is the more useful reason
        let host_error = failed4
            .or(failed6)
            .map(|why| DnsError::Failed(why.to_string()))
            .or_else(|| errors.iter().flatten().next().cloned());
        if let Some(host) = target.host() {
            // the settings are there; the DNS could not tell where the server is
            match host_error {
                // the name exists but has no address
                None => report.problems.push(format!(
                    "Der Servername {host} hat keinen A- und keinen AAAA-Eintrag, darum ist nicht \
                     bekannt, worauf die Domain zeigen soll. Der Betreiber des Servers legt für \
                     {host} einen A- oder AAAA-Eintrag an oder trägt die IP-Adressen des Servers in den Server-Einstellungen ein."
                )),
                Some(DnsError::Failed(why)) => {
                    report.inconclusive = true;
                    report.problems.push(format!(
                        "Die Prüfung ließ sich nicht abschließen: Der DNS-Server ist nicht \
                         erreichbar ({why}), die Adresse des Servers {host} ließ sich nicht \
                         nachschlagen. Das liegt nicht an deinen Einträgen. Prüfe später noch einmal."
                    ));
                }
                Some(DnsError::NoSuchDomain) => report.problems.push(format!(
                    "Der Servername {host} hat selbst keinen DNS-Eintrag, darum ist nicht bekannt, \
                     worauf die Domain zeigen soll. Der Betreiber des Servers legt für {host} einen \
                     A- und AAAA-Eintrag an oder trägt die IP-Adressen des Servers in den Server-Einstellungen ein."
                )),
            }
            return report;
        }
        report.problems.push(
            "Dieser Server kennt seine öffentliche Adresse nicht. Der Betreiber des Servers muss \
             den Namen oder die IP-Adressen des Servers in den Server-Einstellungen eintragen, \
             vorher lässt sich keine \
             Domain prüfen."
                .into(),
        );
        return report;
    }

    let looked = [RecordKind::A, RecordKind::Aaaa].map(|kind| resolver.lookup(domain, kind));
    if let Some(DnsError::Failed(why)) = looked.iter().filter_map(|l| l.as_ref().err()).next() {
        report.inconclusive = true;
        report.problems.push(format!(
            "Die Prüfung ließ sich nicht abschließen: Der DNS-Server ist nicht erreichbar ({why}). \
             Das liegt nicht an deinen Einträgen. Prüfe später noch einmal."
        ));
        return report;
    }
    if looked.iter().all(Result::is_err) {
        report.problems.push(format!(
            "Für {domain} gibt es noch keinen DNS-Eintrag (die Domain wurde nicht gefunden). \
             Lege die genannten Einträge bei deinem DNS-Anbieter an. Es kann einige Minuten \
             dauern, bis sie sichtbar sind."
        ));
        return report;
    }
    let mut records = Vec::new();
    for found in looked.into_iter().flatten() {
        records.extend(found);
    }
    let (links, a, aaaa) = split(&records);

    report.cname_chain.push(domain.to_string());
    let mut at = domain.to_string();
    while let Some(next) = links.get(&at) {
        if report.cname_chain.contains(next) {
            report.problems.push(format!(
                "Die CNAME-Einträge laufen im Kreis ({} und zurück). Ändere einen davon.",
                report.cname_chain.join(" → ")
            ));
            return report;
        }
        if report.cname_chain.len() > MAX_CHAIN {
            report.problems.push(format!(
                "Die Kette aus CNAME-Einträgen ist zu lang (mehr als {MAX_CHAIN} Schritte). \
                 Zeige mit dem CNAME direkter auf {}.",
                target.host.as_deref().unwrap_or("diesen Server")
            ));
            return report;
        }
        report.cname_chain.push(next.clone());
        at = next.clone();
    }
    report.a = a.into_iter().collect();
    report.aaaa = aaaa.into_iter().collect();

    let first4 = want4.first().map(Ipv4Addr::to_string);
    let first6 = want6.first().map(Ipv6Addr::to_string);
    let instead = target
        .host
        .as_ref()
        .map(|h| format!(" (oder lege stattdessen einen CNAME auf {h} an)"))
        .unwrap_or_default();
    if report.a.is_empty() && report.aaaa.is_empty() {
        report.problems.push(if report.cname_chain.len() > 1 {
            format!(
                "Die Kette endet bei {at}: Diesen Namen gibt es nicht oder er hat keine Adresse (kein \
                 A- und kein AAAA-Eintrag). Prüfe das Ziel des letzten CNAME auf Tippfehler."
            )
        } else {
            format!(
                "{domain} zeigt auf keine Adresse: Es gibt weder einen A- noch einen AAAA-Eintrag."
            )
        });
        return report;
    }
    // why an address could not be judged: it may be one the failed server lookup did not deliver
    let mut undecided = None;
    for ip in &report.a {
        if failed4.is_some() && !want4.contains(ip) {
            undecided = failed4;
        } else if want4.is_empty() {
            report.problems.push(format!(
                "Der A-Eintrag {ip} passt nicht: Für diesen Server ist keine IPv4-Adresse hinterlegt."
            ));
        } else if !want4.contains(ip) {
            report.problems.push(format!(
                "Der A-Eintrag (IPv4) zeigt auf {ip}, das ist ein anderer Server als dieser ({}). \
                 Ändere ihn auf {}{instead}.",
                join(&want4),
                first4.as_deref().unwrap_or_default()
            ));
        }
    }
    if report.a.is_empty() && want4.is_empty() {
        // whether an A record is missing is what the failed lookup would have told
        undecided = undecided.or(failed4);
    }
    if report.a.is_empty() && !want4.is_empty() {
        report.problems.push(format!(
            "Es fehlt ein A-Eintrag (IPv4). Lege einen A-Eintrag auf {} an{instead}.",
            first4.as_deref().unwrap_or_default()
        ));
    }
    for ip in &report.aaaa {
        if failed6.is_some() && !want6.contains(ip) {
            undecided = failed6;
        } else if want6.is_empty() {
            report.problems.push(format!(
                "Der AAAA-Eintrag (IPv6) zeigt auf {ip}, aber für diesen Server ist keine IPv6-Adresse \
                 hinterlegt. Entferne den AAAA-Eintrag, sonst erreichen Besucher mit IPv6 diesen \
                 Server nicht."
            ));
        } else if !want6.contains(ip) {
            report.problems.push(format!(
                "Der AAAA-Eintrag (IPv6) zeigt auf {ip}, einen anderen Server als diesen ({}). \
                 Besucher mit IPv6 landen sonst dort. Ändere ihn auf {} oder entferne ihn.",
                join(&want6),
                first6.as_deref().unwrap_or_default()
            ));
        }
    }
    // next to a CNAME there is no room for an AAAA record, so none is suggested
    if report.aaaa.is_empty() && !want6.is_empty() && report.cname_chain.len() == 1 {
        report.notes.push(format!(
            "Es gibt keinen AAAA-Eintrag. Das genügt: Besucher mit IPv6 nutzen dann IPv4. Mit einem \
             AAAA-Eintrag auf {} erreichen sie den Server auch direkt.",
            first6.as_deref().unwrap_or_default()
        ));
    }
    // A CNAME to the server's own name is right by itself: what that name answers is this server,
    // also if it answers differently each time it is asked (round robin, a changing address).
    if target
        .host()
        .is_some_and(|host| report.cname_chain.iter().skip(1).any(|name| name == host))
    {
        report.problems.clear();
    } else if report.cname_chain.len() > 1 && !report.problems.is_empty() {
        let wrong = cname_problem(&report, target, &want4, &want6, [failed4, failed6]);
        report.problems = vec![wrong];
    }
    if let (true, Some(why), Some(host)) = (report.problems.is_empty(), undecided, target.host()) {
        report.inconclusive = true;
        report.problems.push(format!(
            "Die Prüfung ließ sich nicht abschließen: Der DNS-Server hat die Adresse des Servers \
             {host} nicht vollständig geliefert ({why}). Das liegt nicht an deinen Einträgen. \
             Prüfe später noch einmal."
        ));
    }
    report.passed = report.problems.is_empty();
    report
}

/// A domain as typed: lower case, a real host name with at least one dot, not an IP address.
pub fn clean_name(name: &str) -> Result<String, Failure> {
    let name = name.trim().to_ascii_lowercase();
    let last_is_number = name
        .rsplit('.')
        .next()
        .is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()));
    if name.contains('.') && is_host_name(&name) && !last_is_number {
        return Ok(name);
    }
    Err(Failure::Invalid(format!(
        "\"{name}\" ist keine Domain. Erlaubt ist nur der Name ohne https://, Port und Pfad, \
         zum Beispiel check.kunde.example."
    )))
}

pub struct DomainRow {
    pub name: String,
    pub active: bool,
    pub added_ms: u64,
    pub checked_ms: Option<u64>,
    pub result: Value,
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}

/// `records`: whether there are DNS entries to show next to it.
fn status_text(row: &DomainRow, records: bool) -> String {
    let problems = strings(&row.result, "problems");
    let notes = strings(&row.result, "notes");
    match (row.checked_ms, row.active) {
        (None, _) if records => format!(
            "Die Domain ist eingetragen, aber noch nicht geprüft. Lege die DNS-Einträge an und \
             starte dann die Prüfung. Bis dahin wird {} nicht bedient.",
            row.name
        ),
        (None, _) => format!(
            "Die Domain ist eingetragen, aber noch nicht geprüft, und {} wird nicht bedient. Der \
             Server kennt seine eigene Adresse noch nicht, darum kann er keine DNS-Einträge \
             nennen. Wer den Server betreut, trägt sie zuerst in den Server-Einstellungen ein.",
            row.name
        ),
        (Some(_), true) => {
            let mut text = format!(
                "Aktiv: {} zeigt auf diesen Server und wird bedient.",
                row.name
            );
            for note in notes {
                text.push(' ');
                text.push_str(&note);
            }
            text
        }
        (Some(_), false) => format!("Nicht aktiv: {}", problems.join(" ")),
    }
}

impl Service {
    fn dns(&self) -> Result<&Dns, Failure> {
        self.dns.as_ref().ok_or_else(|| {
            Failure::Invalid(
                "Die DNS-Prüfung ist auf diesem Server nicht eingerichtet (kein Name-Server \
                 gefunden). Wer den Server betreut, trägt einen in den Server-Einstellungen ein."
                    .into(),
            )
        })
    }

    /// What entering domains does to the addresses that exist, said where the operator enters one.
    fn notice(&self) -> String {
        let own = self
            .dns
            .as_ref()
            .and_then(|d| d.target.host())
            .map(|h| format!(" und unter {h}"))
            .unwrap_or_default();
        format!(
            "Ab der ersten eingetragenen Domain antwortet dieser Server im Browser nur noch unter \
             aktiven Domains{own}. Lädt ein Formular das Widget unter einer anderen Adresse, \
             funktioniert es erst wieder, wenn du diese Adresse ebenfalls einträgst und prüfst. \
             Entfernst du alle Domains, gilt wieder alles wie vorher."
        )
    }

    fn domain_view(&self, row: &DomainRow) -> Value {
        let records: Vec<Value> = self
            .dns
            .as_ref()
            .map(|d| d.target.records(&row.name))
            .unwrap_or_default()
            .into_iter()
            .map(|r| {
                let mut shown = json!({"type": r.kind, "name": r.name, "value": r.value});
                if let Some(alternative) = r.alternative_to {
                    shown["alternative_to"] = alternative.into();
                }
                shown
            })
            .collect();
        let state = match (row.checked_ms, row.active) {
            (None, _) => "pending",
            (Some(_), true) => "active",
            (Some(_), false) => "failed",
        };
        json!({
            "name": row.name,
            "state": state,
            "active": row.active,
            "added_ms": row.added_ms,
            "checked_ms": row.checked_ms,
            "status_text": status_text(row, !records.is_empty()),
            "problems": row.result.get("problems").cloned().unwrap_or(json!([])),
            "notes": row.result.get("notes").cloned().unwrap_or(json!([])),
            "cname_chain": row.result.get("cname_chain").cloned().unwrap_or(json!([])),
            "a": row.result.get("a").cloned().unwrap_or(json!([])),
            "aaaa": row.result.get("aaaa").cloned().unwrap_or(json!([])),
            "notice": self.notice(),
            "dns_records": records,
        })
    }

    /// Which host names the browser routes answer: everyone while no domain is entered, then only
    /// the active ones.
    fn refresh_served(&self, rows: &[DomainRow]) {
        let served = (!rows.is_empty()).then(|| {
            rows.iter()
                .filter(|r| r.active)
                .map(|r| r.name.clone())
                .collect::<BTreeSet<_>>()
        });
        *self
            .served
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = served;
    }

    pub(crate) fn load_domains(&self) -> Result<(), String> {
        self.refresh_served(&self.db.domains()?);
        Ok(())
    }

    /// `Host` as a browser sent it: lower case, without port.
    pub fn serves_host(&self, host: &str) -> bool {
        let guard = self
            .served
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(active) = guard.as_ref() else {
            return true;
        };
        let host = host.to_ascii_lowercase();
        let name = match host.strip_prefix('[') {
            Some(rest) => rest.split(']').next().unwrap_or_default(),
            None => host.split(':').next().unwrap_or_default(),
        };
        // the server's own name always works: the operator cannot lock the old address out by mistake
        active.contains(name) || self.dns.as_ref().and_then(|d| d.target.host()) == Some(name)
    }

    pub fn list_domains(&self) -> Result<Value, Failure> {
        let rows = self.db.domains().map_err(Failure::Storage)?;
        let server = self.dns.as_ref().map(|d| {
            json!({
                "public_host": d.target.host(),
                "public_ips": d.target.ips().iter().map(IpAddr::to_string).collect::<Vec<_>>(),
            })
        });
        Ok(json!({
            "domains": rows.iter().map(|r| self.domain_view(r)).collect::<Vec<_>>(),
            // said before the first domain is entered, too
            "notice": self.notice(),
            "server": server.unwrap_or(json!({"public_host": null, "public_ips": []})),
        }))
    }

    fn domain_row(&self, name: &str) -> Result<DomainRow, Failure> {
        let name = clean_name(name)?;
        self.db
            .domains()
            .map_err(Failure::Storage)?
            .into_iter()
            .find(|r| r.name == name)
            .ok_or_else(|| Failure::NotFound(format!("Die Domain {name} ist nicht eingetragen.")))
    }

    pub fn domain(&self, name: &str) -> Result<Value, Failure> {
        Ok(self.domain_view(&self.domain_row(name)?))
    }

    /// Enters a domain (again: nothing changes). It is not active until the check passed.
    pub fn add_domain(&self, name: &str, now_ms: u64) -> Result<Value, Failure> {
        let name = clean_name(name)?;
        let mut rows = self.db.domains().map_err(Failure::Storage)?;
        if let Some(row) = rows.iter().find(|r| r.name == name) {
            return Ok(self.domain_view(row));
        }
        let row = DomainRow {
            name,
            active: false,
            added_ms: now_ms,
            checked_ms: None,
            result: json!({}),
        };
        self.db.save_domain(&row).map_err(Failure::Storage)?;
        let view = self.domain_view(&row);
        rows.push(row);
        self.refresh_served(&rows);
        Ok(view)
    }

    /// Looks at the DNS now. Passed: the domain is active. Not passed: it is not, also if it was.
    pub fn check_domain(&self, name: &str, now_ms: u64) -> Result<Value, Failure> {
        let mut row = self.domain_row(name)?;
        let dns = self.dns()?;
        let report = check(dns.resolver.as_ref(), &row.name, &dns.target);
        row.checked_ms = Some(now_ms);
        if report.inconclusive && row.active {
            // nothing was learned: a working domain is not switched off by a DNS outage
            let mut notes = strings(&row.result, "notes");
            notes.retain(|n| !n.starts_with("Die Prüfung ließ sich nicht abschließen"));
            notes.extend(report.problems);
            row.result["notes"] = json!(notes);
            self.db.save_domain(&row).map_err(Failure::Storage)?;
            return Ok(self.domain_view(&row));
        }
        row.active = report.passed;
        row.result = json!({
            "cname_chain": report.cname_chain,
            "a": report.a.iter().map(Ipv4Addr::to_string).collect::<Vec<_>>(),
            "aaaa": report.aaaa.iter().map(Ipv6Addr::to_string).collect::<Vec<_>>(),
            "problems": report.problems,
            "notes": report.notes,
        });
        self.db.save_domain(&row).map_err(Failure::Storage)?;
        self.load_domains().map_err(Failure::Storage)?;
        Ok(self.domain_view(&row))
    }

    pub fn remove_domain(&self, name: &str) -> Result<Value, Failure> {
        let row = self.domain_row(name)?;
        self.db.remove_domain(&row.name).map_err(Failure::Storage)?;
        self.load_domains().map_err(Failure::Storage)?;
        Ok(json!({"removed": row.name}))
    }

    /// The code for the form of a guest site, using a checked domain or the public address.
    pub fn embed_code(&self, integration: &str, domain: Option<&str>) -> Result<Value, Failure> {
        let settings = self.settings();
        let i = settings.integrations().get(integration).ok_or_else(|| {
            Failure::NotFound(format!("Die Einbindung \"{integration}\" gibt es nicht."))
        })?;
        let rows = self.db.domains().map_err(Failure::Storage)?;
        let domains: Vec<&str> = rows
            .iter()
            .filter(|r| r.active)
            .map(|r| r.name.as_str())
            .collect();
        let chosen = match domain {
            Some(name) => {
                let name = clean_name(name)?;
                match rows.iter().find(|r| r.name == name) {
                    Some(row) if row.active => Some(row.name.as_str()),
                    Some(_) => {
                        return Err(Failure::Invalid(format!(
                            "Die Domain {name} ist noch nicht aktiv. Erst die DNS-Prüfung bestehen, \
                             dann gibt es den Einbau-Code."
                        )));
                    }
                    None => {
                        return Err(Failure::NotFound(format!(
                            "Die Domain {name} ist nicht eingetragen."
                        )));
                    }
                }
            }
            None => match domains.as_slice() {
                [only] => Some(*only),
                [] => None,
                many => {
                    return Err(Failure::DomainRequired {
                        message: format!(
                            "Es gibt mehrere aktive Domains ({}). Nenne die gewünschte.",
                            many.join(", ")
                        ),
                        domains: many.iter().map(|name| (*name).to_owned()).collect(),
                    });
                }
            },
        };
        let mut placeholder = false;
        let address = if let Some(name) = chosen {
            format!("https://{name}")
        } else if let Some(public) = self.public_url().filter(|url| {
            url.parse::<axum::http::Uri>().is_ok_and(|uri| {
                matches!(uri.scheme_str(), Some("http" | "https"))
                    && uri.query().is_none()
                    && !url.contains('#')
                    && uri.authority().is_some_and(|authority| {
                        !authority.as_str().contains('@') && self.serves_host(authority.host())
                    })
            })
        }) {
            public.to_owned()
        } else if rows.is_empty() {
            placeholder = true;
            "https://ADRESSE-DEINER-TORWACHE".into()
        } else {
            return Err(Failure::Invalid(
                "Keine Domain ist aktiv. Öffne „Domains“ und schließe die DNS-Prüfung ab.".into(),
            ));
        };
        let script = format!("{address}/turnstile/v0/api.js");
        let verify = format!("{address}/turnstile/v0/siteverify");
        let html = format!(
            "<div class=\"cf-turnstile\" data-sitekey=\"{}\" data-action=\"default\"></div>\n\
             <script src=\"{}\" async defer></script>",
            html_attribute(&i.sitekey),
            html_attribute(&script),
        );
        Ok(json!({
            "domain": chosen, "domains": domains, "address": address, "placeholder": placeholder,
            "sitekey": i.sitekey, "script_url": script, "verify_url": verify, "html": html,
        }))
    }
}

fn html_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
