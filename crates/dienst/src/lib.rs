//! Der Dienst ohne HTTP: Einstellungen laden und neu laden, Aufgaben, Lösungen, Token, Zähler.
//! Die Uhr liefert der Aufrufer (Millisekunden seit 1970).

pub mod http;
mod rate;
pub mod zeige;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use pruefung::einstellungen::{self, Einbindung, IpListe, Modus};
use pruefung::{Bestaetigung, Grund, Schluessel, Verbrauchsliste, Vorgabe};

/// Die IP-Listen, die der Dienst lädt. Noch keine (Paket 3).
pub const GELADEN: &[IpListe] = &[];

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
        Ok(Self {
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

        let mut zuschlag = 0;
        // Die Ausnahmeliste nimmt von Rate und weichen Signalen aus.
        if !e.ausnahme_ips.wert.iter().any(|netz| netz.enthaelt(ip)) {
            if anfrage.automation && e.automation.modus.wert != Modus::Aus {
                self.zaehle(name, "automation_treffer");
                if e.automation.modus.wert == Modus::Erschweren {
                    self.zaehle(name, "automation_erschwert");
                    zuschlag = e.automation.zuschlag_bits.wert;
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
                    self.zaehle(name, "rate_erschwert");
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

    pub fn loese(&self, challenge: &str, nonce: u64, jetzt_ms: u64) -> Result<String, Grund> {
        self.schluessel
            .loesen(challenge, nonce, jetzt_ms)
            .inspect_err(|grund| {
                let konfig = self.konfig();
                let name = self
                    .schluessel
                    .sitekey_von(challenge)
                    .and_then(|s| konfig.secrets.get(&s));
                self.zaehle(name.map_or("-", |(name, _)| name), grund.kennung());
            })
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
