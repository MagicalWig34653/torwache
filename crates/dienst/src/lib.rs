//! Der Dienst ohne HTTP: Einstellungen laden und neu laden, Aufgaben, Lösungen, Token, Zähler.
//! Die Uhr liefert der Aufrufer (Millisekunden seit 1970).

pub mod http;
pub mod ip_lists;
mod rate;
pub mod zeige;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};

use pruefung::einstellungen::{self, Einbindung, IpListe, Modus, Signal};
use pruefung::{Bestaetigung, Grund, Schluessel, Verbrauchsliste, Vorgabe};

use crate::ip_lists::Loaded;

/// Verbrauchsliste höchstens so lang; ist sie voll, wird nichts Altes verdrängt.
const VERBRAUCH_HOECHSTENS: usize = 100_000;
/// Zusätzliche Bits ab `erschweren_ab`.
const RATE_ZUSCHLAG_BITS: u8 = 2;
/// Alle Zuschläge zusammen.
const ZUSCHLAG_HOECHSTENS: u8 = 6;
const SECRET_MINDESTENS: usize = 16;
const ACTION_HOECHSTENS: usize = 64;

pub struct Pfade {
    pub konfig: PathBuf,
    pub schluessel: PathBuf,
    pub verbrauch: PathBuf,
    /// Directory for the fetched IP lists.
    pub lists: PathBuf,
}

pub struct Anfrage<'a> {
    pub sitekey: &'a str,
    pub action: &'a str,
    /// `navigator.webdriver`, wie vom Widget gemeldet.
    pub automation: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Ausgabe {
    pub challenge: String,
    pub bits: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ablehnung {
    UnbekannterSitekey,
    FalscherOrigin,
    UngueltigeAnfrage,
    Rate { retry_after_s: u64 },
}

pub type Zaehler = BTreeMap<String, BTreeMap<&'static str, u64>>;

/// One list in `healthz`.
pub struct ListStatus {
    pub name: &'static str,
    /// `ok`, `stale` (no longer counted) or `missing`.
    pub state: &'static str,
    pub age_hours: Option<u64>,
    pub entries: usize,
}

/// Counter names per list: hit on a challenge, raised difficulty, hit on a solution.
fn list_counters(list: IpListe) -> [&'static str; 3] {
    match list {
        IpListe::Tor => ["tor_hit", "tor_raised", "tor_solve_hit"],
        IpListe::SpamhausDrop => [
            "spamhaus_drop_hit",
            "spamhaus_drop_raised",
            "spamhaus_drop_solve_hit",
        ],
        IpListe::Rechenzentren => [
            "rechenzentren_hit",
            "rechenzentren_raised",
            "rechenzentren_solve_hit",
        ],
    }
}

/// Eine geprüfte Konfigurationsdatei samt Secrets.
struct Konfig {
    einbindungen: BTreeMap<String, Einbindung>,
    /// je `sitekey`: Name der Einbindung und ihr Secret
    secrets: HashMap<String, (String, Vec<u8>)>,
}

impl Konfig {
    fn lies(pfad: &Path, geladen: &[IpListe]) -> Result<Self, String> {
        let einbindungen = einbindungen(pfad, geladen)?;
        let mut secrets = HashMap::new();
        for (name, e) in &einbindungen {
            let wo = format!(
                "[einbindung.{name}]: secret_datei {}",
                e.secret_datei.display()
            );
            let inhalt = std::fs::read(&e.secret_datei)
                .map_err(|f| format!("{wo} nicht lesbar: {}", systemfehler(&f)))?;
            let secret = inhalt.trim_ascii_end();
            if secret.len() < SECRET_MINDESTENS {
                return Err(format!("{wo} hat weniger als {SECRET_MINDESTENS} Zeichen"));
            }
            secrets.insert(e.sitekey.clone(), (name.clone(), secret.to_vec()));
        }
        Ok(Self {
            einbindungen,
            secrets,
        })
    }
}

/// Warum eine Datei oder Adresse nicht geht, auf Deutsch.
pub fn systemfehler(f: &io::Error) -> String {
    match f.kind() {
        io::ErrorKind::NotFound => "gibt es nicht".into(),
        io::ErrorKind::PermissionDenied => "keine Berechtigung".into(),
        io::ErrorKind::IsADirectory => "ist ein Ordner".into(),
        io::ErrorKind::AddrInUse => "die Adresse ist schon belegt".into(),
        io::ErrorKind::AddrNotAvailable => "diese Adresse hat der Rechner nicht".into(),
        io::ErrorKind::InvalidInput => "keine gültige Adresse (Beispiel: 127.0.0.1:8080)".into(),
        _ => format!("Fehler des Betriebssystems ({f})"),
    }
}

/// Nur die Einstellungen, ohne Secrets (für `zeige`).
fn einbindungen(pfad: &Path, geladen: &[IpListe]) -> Result<BTreeMap<String, Einbindung>, String> {
    let wo = pfad.display();
    let text = std::fs::read_to_string(pfad)
        .map_err(|f| format!("{wo} nicht lesbar: {}", systemfehler(&f)))?;
    let alle = einstellungen::lade(&text, geladen).map_err(|f| format!("{wo}: {f}"))?;
    if alle.is_empty() {
        return Err(format!("{wo}: keine Einbindung eingetragen"));
    }
    Ok(alle)
}

/// Start- und Prüfschritt für `pruefe`: dieselben Regeln wie beim Laden, ohne etwas zu ändern.
pub fn pruefe_datei(pfad: &Path, geladen: &[IpListe]) -> Result<Vec<String>, String> {
    Konfig::lies(pfad, geladen).map(|k| k.einbindungen.into_keys().collect())
}

/// Host aus einem `Origin` wie `https://www.example.org:8443`.
fn origin_host(origin: &str) -> Option<&str> {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))?;
    match rest.strip_prefix('[') {
        Some(v6) => v6.split_once(']').map(|(host, _)| host),
        None => rest.split(':').next(),
    }
}

fn erlaubt(e: &Einbindung, host: &str) -> bool {
    e.hosts.wert.iter().any(|h| h.eq_ignore_ascii_case(host))
}

/// The exception list exempts from the rate limit and from soft signals.
fn is_exempt(e: &Einbindung, ip: IpAddr) -> bool {
    e.ausnahme_ips.wert.iter().any(|netz| netz.enthaelt(ip))
}

/// Nach einem Absturz in einem anderen Faden geht es mit den Daten weiter.
fn sperre<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Dienst {
    konfig_pfad: PathBuf,
    geladen: Vec<IpListe>,
    schluessel: Schluessel,
    konfig: RwLock<Arc<Konfig>>,
    liste: Mutex<Verbrauchsliste>,
    raten: Mutex<rate::Raten>,
    zaehler: Mutex<Zaehler>,
    lists_dir: PathBuf,
    lists: RwLock<Vec<(IpListe, Loaded)>>,
}

impl Dienst {
    pub fn start(pfade: Pfade, geladen: &[IpListe], jetzt_ms: u64) -> Result<Self, String> {
        let wo = pfade.schluessel.display();
        let bytes = std::fs::read(&pfade.schluessel)
            .map_err(|f| format!("Signaturschlüssel {wo} nicht lesbar: {}", systemfehler(&f)))?;
        let schluessel = Schluessel::neu(&bytes)
            .ok_or_else(|| format!("Signaturschlüssel {wo} ist kürzer als 32 Bytes"))?;
        let konfig = Konfig::lies(&pfade.konfig, geladen)?;
        let liste = Verbrauchsliste::oeffnen(&pfade.verbrauch, VERBRAUCH_HOECHSTENS, jetzt_ms);
        let lists = geladen
            .iter()
            .filter_map(|&l| Some((l, ip_lists::restore(&pfade.lists, l)?)))
            .collect();
        Ok(Self {
            lists_dir: pfade.lists,
            lists: RwLock::new(lists),
            konfig_pfad: pfade.konfig,
            geladen: geladen.to_vec(),
            schluessel,
            konfig: RwLock::new(Arc::new(konfig)),
            liste: Mutex::new(liste),
            raten: Mutex::default(),
            zaehler: Mutex::default(),
        })
    }

    /// Liest Datei und Secrets neu. Bei einem Fehler gilt die letzte gute Fassung weiter.
    pub fn lade_neu(&self) -> Result<(), String> {
        let neu = Arc::new(Konfig::lies(&self.konfig_pfad, &self.geladen)?);
        *self.konfig.write().unwrap_or_else(PoisonError::into_inner) = neu;
        Ok(())
    }

    fn konfig(&self) -> Arc<Konfig> {
        self.konfig
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Takes over new content of a list after the checks and stores it on the volume.
    pub fn update_list(
        &self,
        list: IpListe,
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

    fn read_lists(&self) -> RwLockReadGuard<'_, Vec<(IpListe, Loaded)>> {
        self.lists.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn fetched_ms(&self, list: IpListe) -> Option<u64> {
        let lists = self.read_lists();
        let found = lists.iter().find(|(l, _)| *l == list);
        found.map(|(_, c)| c.fetched_ms)
    }

    /// Age and size of every list the service loads.
    pub fn list_status(&self, now_ms: u64) -> Vec<ListStatus> {
        let lists = self.read_lists();
        self.geladen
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
    fn list_hits(&self, e: &Einbindung, ip: IpAddr, now_ms: u64) -> Vec<(IpListe, Signal)> {
        let lists = self.read_lists();
        lists
            .iter()
            .filter(|(_, c)| c.is_fresh(now_ms) && c.set.contains(ip))
            .map(|&(list, _)| match list {
                IpListe::Tor => (list, e.tor),
                IpListe::SpamhausDrop => (list, e.spamhaus_drop),
                IpListe::Rechenzentren => (list, e.rechenzentren),
            })
            .filter(|(_, s)| s.modus.wert != Modus::Aus)
            .collect()
    }

    fn zaehle(&self, einbindung: &str, was: &'static str) {
        let mut alle = sperre(&self.zaehler);
        *alle
            .entry(einbindung.to_string())
            .or_default()
            .entry(was)
            .or_default() += 1;
    }

    pub fn aufgabe(
        &self,
        anfrage: &Anfrage,
        origin: Option<&str>,
        ip: IpAddr,
        jetzt_ms: u64,
    ) -> Result<Ausgabe, Ablehnung> {
        let konfig = self.konfig();
        let (name, e) = konfig
            .einbindungen
            .iter()
            .find(|(_, e)| e.sitekey == anfrage.sitekey)
            .ok_or(Ablehnung::UnbekannterSitekey)?;
        let host = origin
            .and_then(origin_host)
            .filter(|host| erlaubt(e, host))
            .ok_or(Ablehnung::FalscherOrigin)?;
        if anfrage.action.is_empty() || anfrage.action.len() > ACTION_HOECHSTENS {
            return Err(Ablehnung::UngueltigeAnfrage);
        }

        // soft signals do not add up: the largest surcharge applies
        let mut zuschlag = 0;
        if !is_exempt(e, ip) {
            if anfrage.automation && e.automation.modus.wert != Modus::Aus {
                self.zaehle(name, "automation_hit");
                if e.automation.modus.wert == Modus::Erschweren {
                    self.zaehle(name, "automation_raised");
                    zuschlag = e.automation.zuschlag_bits.wert;
                }
            }
            for (list, signal) in self.list_hits(e, ip, jetzt_ms) {
                let [hit, raised, _] = list_counters(list);
                self.zaehle(name, hit);
                if signal.modus.wert == Modus::Erschweren {
                    self.zaehle(name, raised);
                    zuschlag = zuschlag.max(signal.zuschlag_bits.wert);
                }
            }
            if e.rate_an.wert {
                let anzahl = sperre(&self.raten)
                    .zaehle(name, ip, e.fenster_s.wert, e.ablehnen_ab.wert, jetzt_ms)
                    .map_err(|retry_after_s| {
                        self.zaehle(name, "rate_limited");
                        Ablehnung::Rate { retry_after_s }
                    })?;
                if anzahl >= e.erschweren_ab.wert {
                    self.zaehle(name, "rate_raised");
                    zuschlag += RATE_ZUSCHLAG_BITS;
                }
            }
        }

        let vorgabe = Vorgabe {
            sitekey: &e.sitekey,
            action: anfrage.action,
            host: &host.to_ascii_lowercase(),
            bits: e.pow_bits.wert + zuschlag.min(ZUSCHLAG_HOECHSTENS),
            mindestalter_ms: if e.mindestalter_an.wert {
                e.mindestalter_ms.wert
            } else {
                0
            },
        };
        let mut zufall = [0; 16];
        getrandom::fill(&mut zufall).expect("Zufall des Systems");
        self.zaehle(name, "challenge");
        Ok(Ausgabe {
            challenge: self.schluessel.aufgabe(&vorgabe, zufall, jetzt_ms),
            bits: vorgabe.bits,
        })
    }

    pub fn loese(
        &self,
        challenge: &str,
        nonce: u64,
        ip: IpAddr,
        jetzt_ms: u64,
    ) -> Result<String, Grund> {
        let token = self
            .schluessel
            .loesen(challenge, nonce, jetzt_ms)
            .inspect_err(|grund| {
                let konfig = self.konfig();
                let name = self
                    .schluessel
                    .sitekey_von(challenge)
                    .and_then(|s| konfig.secrets.get(&s));
                self.zaehle(name.map_or("-", |(name, _)| name), grund.kennung());
            })?;
        let konfig = self.konfig();
        let integration = self
            .schluessel
            .sitekey_von(challenge)
            .and_then(|s| konfig.secrets.get(&s))
            .and_then(|(name, _)| konfig.einbindungen.get_key_value(name));
        if let Some((name, e)) = integration
            && !is_exempt(e, ip)
        {
            for (list, _) in self.list_hits(e, ip, jetzt_ms) {
                self.zaehle(name, list_counters(list)[2]);
            }
        }
        Ok(token)
    }

    /// Prüft ein Token für den Server des Betreibers und verbraucht es.
    pub fn pruefe(
        &self,
        secret: &str,
        token: &str,
        action: &str,
        jetzt_ms: u64,
    ) -> Result<Bestaetigung, Grund> {
        let konfig = self.konfig();
        let name = RefCell::new("-");
        let secret_von = |sitekey: &str| {
            konfig.secrets.get(sitekey).map(|(n, s)| {
                name.replace(n);
                s.as_slice()
            })
        };
        let ergebnis = self.schluessel.einloesen(
            token,
            secret.as_bytes(),
            action,
            secret_von,
            &mut sperre(&self.liste),
            jetzt_ms,
        );
        let was = ergebnis.as_ref().map_or_else(|g| g.kennung(), |_| "ok");
        self.zaehle(*name.borrow(), was);
        ergebnis
    }

    /// Darf eine Seite mit diesem `Origin` die Antwort lesen (CORS)?
    pub fn erlaubter_origin(&self, origin: &str) -> bool {
        origin_host(origin).is_some_and(|host| {
            self.konfig()
                .einbindungen
                .values()
                .any(|e| erlaubt(e, host))
        })
    }

    /// Je Einbindung `ok` oder `abweichend` (Mindestalter oder Rate aus).
    pub fn gesund(&self) -> BTreeMap<String, &'static str> {
        self.konfig()
            .einbindungen
            .iter()
            .map(|(name, e)| {
                let zustand = if e.abweichend() { "abweichend" } else { "ok" };
                (name.clone(), zustand)
            })
            .collect()
    }

    /// Für das Log: welche Einbindung weniger schützt, und wodurch.
    pub fn warnungen(&self) -> Vec<String> {
        let konfig = self.konfig();
        let abweichend = konfig.einbindungen.iter().filter(|(_, e)| e.abweichend());
        abweichend
            .map(|(name, e)| {
                let aus = match (e.mindestalter_an.wert, e.rate_an.wert) {
                    (false, false) => "Mindestalter und Rate",
                    (false, true) => "Mindestalter",
                    _ => "Rate",
                };
                format!("Warnung: [einbindung.{name}] schützt weniger: {aus} aus")
            })
            .collect()
    }

    pub fn zaehler(&self) -> Zaehler {
        sperre(&self.zaehler).clone()
    }

    /// Vergisst abgelaufene Raten-Fenster und damit die IPs darin.
    pub fn raeume(&self, jetzt_ms: u64) {
        sperre(&self.raten).raeume(jetzt_ms);
    }
}
