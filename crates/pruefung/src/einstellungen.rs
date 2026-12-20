//! Einstellungen je Einbindung (KONZEPT.md Abschnitt 6): eingebaut → Dienst (`[standard]`) →
//! Einbindung, **je Feld** vererbt. Reine Funktion über den Text der Konfigurationsdatei.

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, de::Error};

/// Die IP-Listen, die der Dienst kennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpListe {
    Tor,
    SpamhausDrop,
    Rechenzentren,
}

/// Woher ein Wert stammt (für `torwache zeige`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Herkunft {
    Eingebaut,
    Dienst,
    Einbindung,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wert<T> {
    pub wert: T,
    pub herkunft: Herkunft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modus {
    Aus,
    Zaehlen,
    Erschweren,
}

/// Ein weiches Signal: lehnt nie ab.
#[derive(Debug, Clone, Copy)]
pub struct Signal {
    pub modus: Wert<Modus>,
    pub zuschlag_bits: Wert<u8>,
}

/// Adresse oder Netz der Ausnahmeliste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Netz {
    pub adresse: IpAddr,
    pub praefix: u8,
}

impl Netz {
    /// `192.0.2.0/24` oder eine einzelne Adresse. `/0` nähme jede Adresse und ist nicht erlaubt.
    pub fn lies(text: &str) -> Option<Netz> {
        let (adresse, praefix) = match text.split_once('/') {
            Some((a, p)) => (a, Some(p)),
            None => (text, None),
        };
        let adresse: IpAddr = adresse.parse().ok()?;
        let laenge = if adresse.is_ipv4() { 32 } else { 128 };
        let praefix = praefix.map_or(Some(laenge), |p| p.parse().ok())?;
        (1..=laenge)
            .contains(&praefix)
            .then_some(Netz { adresse, praefix })
    }

    /// Eine IPv4-Adresse in IPv6-Schreibweise zählt als IPv4.
    pub fn enthaelt(&self, ip: IpAddr) -> bool {
        let gleich = |a: u128, b: u128, breite: u32| {
            (a ^ b)
                .checked_shr(breite - u32::from(self.praefix))
                .unwrap_or(0)
                == 0
        };
        match (self.adresse, ip.to_canonical()) {
            (IpAddr::V4(netz), IpAddr::V4(ip)) => {
                gleich(netz.to_bits().into(), ip.to_bits().into(), 32)
            }
            (IpAddr::V6(netz), IpAddr::V6(ip)) => gleich(netz.to_bits(), ip.to_bits(), 128),
            _ => false,
        }
    }
}

/// Die aufgelösten Werte einer Einbindung.
#[derive(Debug)]
pub struct Einbindung {
    pub sitekey: String,
    pub secret_datei: PathBuf,
    pub hosts: Wert<Vec<String>>,
    pub mindestalter_an: Wert<bool>,
    pub mindestalter_ms: Wert<u64>,
    pub pow_bits: Wert<u8>,
    pub rate_an: Wert<bool>,
    pub fenster_s: Wert<u32>,
    pub erschweren_ab: Wert<u32>,
    pub ablehnen_ab: Wert<u32>,
    pub automation: Signal,
    pub tor: Signal,
    pub spamhaus_drop: Signal,
    pub rechenzentren: Signal,
    pub ausnahme_ips: Wert<Vec<Netz>>,
}

impl Einbindung {
    /// Schützt weniger als vorgesehen: Mindestalter oder Rate sind aus.
    pub fn abweichend(&self) -> bool {
        !self.mindestalter_an.wert || !self.rate_an.wert
    }
}

#[derive(Debug)]
pub struct Konfigfehler(String);

impl std::fmt::Display for Konfigfehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Konfigfehler {}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Datei {
    standard: Ebene,
    einbindung: BTreeMap<String, Ebene>,
}

/// `[standard]` oder `[einbindung.<name>]`, wie geschrieben.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Ebene {
    sitekey: Option<String>,
    secret_datei: Option<PathBuf>,
    hosts: Option<Vec<String>>,
    mindestalter: MindestalterRoh,
    pow: PowRoh,
    rate: RateRoh,
    automation: SignalRoh,
    ip_listen: ListenRoh,
    ausnahme_ips: Option<Vec<String>>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum AnAus {
    An,
    Aus,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct MindestalterRoh {
    modus: Option<AnAus>,
    sekunden: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct PowRoh {
    bits: Option<u8>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct RateRoh {
    modus: Option<AnAus>,
    fenster_s: Option<u32>,
    erschweren_ab: Option<u32>,
    ablehnen_ab: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct SignalRoh {
    modus: Option<Modus>,
    zuschlag_bits: Option<u8>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct ListenRoh {
    #[serde(deserialize_with = "kurz_oder_tabelle")]
    tor: SignalRoh,
    #[serde(deserialize_with = "kurz_oder_tabelle")]
    spamhaus_drop: SignalRoh,
    #[serde(deserialize_with = "kurz_oder_tabelle")]
    rechenzentren: SignalRoh,
}

/// `tor = "aus"` ist die Kurzform von `tor = { modus = "aus" }`.
fn kurz_oder_tabelle<'de, D: Deserializer<'de>>(d: D) -> Result<SignalRoh, D::Error> {
    let mut wert = toml::Value::deserialize(d)?;
    if wert.is_str() {
        wert = toml::Value::Table([("modus".to_string(), wert)].into_iter().collect());
    }
    wert.try_into().map_err(D::Error::custom)
}

/// Prüft die Datei und löst jede Einbindung auf. `geladen` sind die IP-Listen, die der Dienst
/// lädt; eine nicht geladene Liste einzuschalten ist ein Fehler. Schlüssel der Karte ist der Name
/// der Einbindung.
pub fn lade(toml: &str, geladen: &[IpListe]) -> Result<BTreeMap<String, Einbindung>, Konfigfehler> {
    let datei: Datei = toml::from_str(toml).map_err(|e| toml_fehler(toml, &e))?;
    let dienst = &datei.standard;
    if dienst.sitekey.is_some() || dienst.secret_datei.is_some() {
        return Err(Konfigfehler(
            "[standard]: sitekey und secret_datei gehören in die Einbindung".into(),
        ));
    }
    pruefe_ebene(dienst, "[standard]", geladen)?;

    let mut sitekeys = HashSet::new();
    let mut ergebnis = BTreeMap::new();
    for (name, eigen) in &datei.einbindung {
        let wo = format!("[einbindung.{name}]");
        if name == "ip_listen" {
            return Err(Konfigfehler(format!(
                "{wo}: der Name „ip_listen“ ist für die IP-Listen in healthz vergeben"
            )));
        }
        pruefe_ebene(eigen, &wo, geladen)?;
        let einbindung = loese_auf(&wo, dienst, eigen, geladen)?;
        if !sitekeys.insert(einbindung.sitekey.clone()) {
            return Err(Konfigfehler(format!(
                "{wo}: sitekey „{}“ ist doppelt",
                einbindung.sitekey
            )));
        }
        ergebnis.insert(name.clone(), einbindung);
    }
    Ok(ergebnis)
}

/// Übersetzt die Meldung des TOML-Lesers. Wiederholt nur Schlüssel- und Modusnamen, nie sonstige
/// Werte: Ein versehentlich eingetragenes Geheimnis darf nicht ins Log.
fn toml_fehler(text: &str, fehler: &toml::de::Error) -> Konfigfehler {
    let stelle = fehler.span().map_or(0, |s| s.start);
    let davor = &text[..stelle];
    let zeile = davor.matches('\n').count() + 1;
    let meldung = fehler.message().lines().next().unwrap_or_default();
    // `unknown field `x`, expected one of `a`, `b``: jeder zweite Teil ist ein Name
    let mut namen = meldung.split('`').skip(1).step_by(2);
    let mut unbekannt = |was: &str| {
        let name = namen.next().unwrap_or_default();
        let erlaubt: Vec<&str> = namen.by_ref().collect();
        format!("{was} „{name}“. Erlaubt: {}", erlaubt.join(", "))
    };
    let was = if meldung.starts_with("unknown field") {
        unbekannt("unbekannter Schlüssel")
    } else if meldung.starts_with("unknown variant") {
        unbekannt("unbekannter Wert")
    } else if meldung.starts_with("invalid type") || meldung.starts_with("invalid value") {
        // der Name links vom letzten `=` in derselben Zeile, falls dort einer steht
        let anfang = davor.rsplit('\n').next().unwrap_or_default();
        let name = anfang.rsplit_once('=').and_then(|(links, _)| {
            links
                .trim_end()
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
        });
        match name {
            Some(name) => format!("„{name}“ hat die falsche Art oder Größe von Wert"),
            None => "Wert hat die falsche Art oder Größe".into(),
        }
    } else if meldung.starts_with("duplicate key") {
        "Schlüssel steht doppelt da".into()
    } else {
        "kein gültiges TOML (Anführungszeichen, Klammern und „=“ prüfen)".into()
    };
    Konfigfehler(format!("Zeile {zeile}: {was}"))
}

fn bereich<T: PartialOrd + std::fmt::Display>(
    wo: &str,
    feld: &str,
    wert: Option<T>,
    erlaubt: RangeInclusive<T>,
) -> Result<(), Konfigfehler> {
    match wert {
        Some(w) if !erlaubt.contains(&w) => {
            let komma = |z: &T| z.to_string().replace('.', ",");
            Err(Konfigfehler(format!(
                "{wo}: {feld} = {} liegt außerhalb des erlaubten Bereichs ({} bis {})",
                komma(&w),
                komma(erlaubt.start()),
                komma(erlaubt.end())
            )))
        }
        _ => Ok(()),
    }
}

/// Prüft jeden geschriebenen Wert, auch wenn ihn eine andere Stufe überdeckt: feste Bereiche,
/// und eingeschaltet werden kann nur eine IP-Liste, die der Dienst lädt.
fn pruefe_ebene(e: &Ebene, wo: &str, geladen: &[IpListe]) -> Result<(), Konfigfehler> {
    bereich(
        wo,
        "mindestalter.sekunden",
        e.mindestalter.sekunden,
        0.5..=5.0,
    )?;
    bereich(wo, "pow.bits", e.pow.bits, 10..=22)?;
    bereich(wo, "rate.fenster_s", e.rate.fenster_s, 60..=3600)?;
    bereich(wo, "rate.erschweren_ab", e.rate.erschweren_ab, 1..=100_000)?;
    bereich(wo, "rate.ablehnen_ab", e.rate.ablehnen_ab, 1..=100_000)?;
    for (feld, signal) in [
        ("automation", &e.automation),
        ("ip_listen.tor", &e.ip_listen.tor),
        ("ip_listen.spamhaus_drop", &e.ip_listen.spamhaus_drop),
        ("ip_listen.rechenzentren", &e.ip_listen.rechenzentren),
    ] {
        let feld = format!("{feld}.zuschlag_bits");
        bereich(wo, &feld, signal.zuschlag_bits, 1..=6)?;
    }
    netze(wo, e.ausnahme_ips.as_deref())?;
    for (liste, feld, signal) in [
        (IpListe::Tor, "tor", &e.ip_listen.tor),
        (
            IpListe::SpamhausDrop,
            "spamhaus_drop",
            &e.ip_listen.spamhaus_drop,
        ),
        (
            IpListe::Rechenzentren,
            "rechenzentren",
            &e.ip_listen.rechenzentren,
        ),
    ] {
        let modus = match signal.modus {
            Some(Modus::Zaehlen) => "zaehlen",
            Some(Modus::Erschweren) => "erschweren",
            Some(Modus::Aus) | None => continue,
        };
        if !geladen.contains(&liste) {
            return Err(Konfigfehler(format!(
                "{wo}: ip_listen.{feld} = „{modus}“, aber der Dienst lädt diese Liste nicht. \
                 Auf „aus“ setzen oder die Liste im Dienst laden."
            )));
        }
    }
    Ok(())
}

fn netze(wo: &str, texte: Option<&[String]>) -> Result<Option<Vec<Netz>>, Konfigfehler> {
    texte
        .map(|alle| {
            alle.iter()
                .map(|t| {
                    Netz::lies(t).ok_or_else(|| {
                        Konfigfehler(format!(
                            "{wo}: ausnahme_ips: „{t}“ ist keine gültige Adresse und kein \
                             gültiges Netz (Beispiel: 192.0.2.0/24, /0 ist nicht erlaubt)"
                        ))
                    })
                })
                .collect()
        })
        .transpose()
}

fn waehle<T>(eingebaut: T, dienst: Option<T>, eigen: Option<T>) -> Wert<T> {
    let (wert, herkunft) = match (eigen, dienst) {
        (Some(w), _) => (w, Herkunft::Einbindung),
        (None, Some(w)) => (w, Herkunft::Dienst),
        (None, None) => (eingebaut, Herkunft::Eingebaut),
    };
    Wert { wert, herkunft }
}

fn signal(dienst: &SignalRoh, eigen: &SignalRoh) -> Signal {
    Signal {
        modus: waehle(Modus::Zaehlen, dienst.modus, eigen.modus),
        zuschlag_bits: waehle(2, dienst.zuschlag_bits, eigen.zuschlag_bits),
    }
}

fn loese_auf(
    wo: &str,
    dienst: &Ebene,
    eigen: &Ebene,
    geladen: &[IpListe],
) -> Result<Einbindung, Konfigfehler> {
    let fehlt = |feld: &str| Konfigfehler(format!("{wo}: {feld} fehlt"));
    let sitekey = eigen.sitekey.clone().filter(|s| !s.is_empty());
    let hosts = waehle(vec![], dienst.hosts.clone(), eigen.hosts.clone());
    if hosts.wert.is_empty() {
        return Err(fehlt("hosts"));
    }

    // nur der eingebaute Wert kann hier noch eingeschaltet sein (siehe `pruefe_ebene`)
    let liste = |liste: IpListe, dienst: &SignalRoh, eigen: &SignalRoh| {
        let mut s = signal(dienst, eigen);
        if !geladen.contains(&liste) {
            s.modus = Wert {
                wert: Modus::Aus,
                herkunft: Herkunft::Dienst,
            };
        }
        s
    };
    let (d, e) = (&dienst.ip_listen, &eigen.ip_listen);

    let an = |m: Wert<AnAus>| Wert {
        wert: matches!(m.wert, AnAus::An),
        herkunft: m.herkunft,
    };
    let ms = |s: f64| (s * 1000.0).round() as u64;
    let einbindung = Einbindung {
        sitekey: sitekey.ok_or_else(|| fehlt("sitekey"))?,
        secret_datei: eigen
            .secret_datei
            .clone()
            .ok_or_else(|| fehlt("secret_datei"))?,
        hosts,
        mindestalter_an: an(waehle(
            AnAus::An,
            dienst.mindestalter.modus,
            eigen.mindestalter.modus,
        )),
        mindestalter_ms: waehle(
            1500,
            dienst.mindestalter.sekunden.map(ms),
            eigen.mindestalter.sekunden.map(ms),
        ),
        pow_bits: waehle(16, dienst.pow.bits, eigen.pow.bits),
        rate_an: an(waehle(AnAus::An, dienst.rate.modus, eigen.rate.modus)),
        fenster_s: waehle(300, dienst.rate.fenster_s, eigen.rate.fenster_s),
        erschweren_ab: waehle(40, dienst.rate.erschweren_ab, eigen.rate.erschweren_ab),
        ablehnen_ab: waehle(128, dienst.rate.ablehnen_ab, eigen.rate.ablehnen_ab),
        automation: signal(&dienst.automation, &eigen.automation),
        tor: liste(IpListe::Tor, &d.tor, &e.tor),
        spamhaus_drop: liste(IpListe::SpamhausDrop, &d.spamhaus_drop, &e.spamhaus_drop),
        rechenzentren: liste(IpListe::Rechenzentren, &d.rechenzentren, &e.rechenzentren),
        ausnahme_ips: waehle(
            vec![],
            netze("[standard]", dienst.ausnahme_ips.as_deref())?,
            netze(wo, eigen.ausnahme_ips.as_deref())?,
        ),
    };
    if einbindung.ablehnen_ab.wert < einbindung.erschweren_ab.wert {
        return Err(Konfigfehler(format!(
            "{wo}: rate.ablehnen_ab ist kleiner als rate.erschweren_ab"
        )));
    }
    Ok(einbindung)
}
