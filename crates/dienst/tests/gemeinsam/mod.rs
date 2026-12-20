//! Testumgebung: Konfiguration, Secrets und Schlüssel in einem leeren Ordner. Nur erfundene Werte.

#![allow(dead_code)] // jede Testdatei nutzt nur einen Teil

use std::net::IpAddr;
use std::path::PathBuf;

use dienst::{Ablehnung, Anfrage, Ausgabe, Dienst, Pfade};
use pruefung::einstellungen::IpListe;
use pruefung::nullbits;

pub const ALL_LISTS: &[IpListe] = &[IpListe::Tor, IpListe::SpamhausDrop, IpListe::Rechenzentren];

/// A list that passes every check: `count` public addresses from 5.0.0.0 upwards plus `extra`.
pub fn list_of(count: u32, extra: &[&str]) -> String {
    let filler = (0..count)
        .map(|i| format!("5.{}.{}.{}\n", i / 32_768, (i / 128) % 256, (i % 128) * 2));
    filler
        .chain(extra.iter().map(|e| format!("{e}\n")))
        .collect()
}

pub const T: u64 = 1_800_000_000_000;
pub const SECRET_KONTAKT: &str = "secret-kontakt-0123456789";
pub const SECRET_PARTNER: &str = "secret-partner-0123456789";
pub const ORIGIN_KONTAKT: &str = "https://www.example.org";
pub const ORIGIN_PARTNER: &str = "https://partner.example.org";

pub const KONFIG: &str = r#"
[standard]
pow = { bits = 10 }

[einbindung.kontakt]
sitekey = "sk_kontakt_0001"
secret_datei = "{dir}/kontakt_secret"
hosts = ["www.example.org"]
automation = { modus = "erschweren" }

[einbindung.partner]
sitekey = "sk_partner_0002"
secret_datei = "{dir}/partner_secret"
hosts = ["partner.example.org"]
rate = { erschweren_ab = 120, ablehnen_ab = 400 }
ausnahme_ips = ["192.0.2.0/24"]
"#;

pub struct Umgebung {
    pub dir: tempfile::TempDir,
}

impl Umgebung {
    pub fn neu(konfig: &str) -> Self {
        let u = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        u.schreibe("kontakt_secret", &format!("{SECRET_KONTAKT}\n"));
        u.schreibe("partner_secret", SECRET_PARTNER);
        u.schreibe("schluessel", &"k".repeat(32));
        u.schreibe_konfig(konfig);
        u
    }

    pub fn pfad(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn schreibe(&self, name: &str, inhalt: &str) {
        std::fs::write(self.pfad(name), inhalt).unwrap();
    }

    pub fn schreibe_konfig(&self, konfig: &str) {
        let dir = self.dir.path().to_str().unwrap();
        self.schreibe("torwache.toml", &konfig.replace("{dir}", dir));
    }

    pub fn pfade(&self) -> Pfade {
        Pfade {
            konfig: self.pfad("torwache.toml"),
            schluessel: self.pfad("schluessel"),
            verbrauch: self.pfad("verbrauch"),
            lists: self.pfad("lists"),
        }
    }

    /// Ein Dienst, der schon einmal lief: die Verbrauchsdatei ist da.
    pub fn dienst(&self) -> Dienst {
        if !self.pfad("verbrauch").exists() {
            self.schreibe("verbrauch", "torwache-verbrauch 1 0\n");
        }
        Dienst::start(self.pfade(), &[], T).unwrap()
    }

    /// A service that loads all three IP lists; none has content until it is updated.
    pub fn service_with_lists(&self, now: u64) -> Dienst {
        if !self.pfad("verbrauch").exists() {
            self.schreibe("verbrauch", "torwache-verbrauch 1 0\n");
        }
        Dienst::start(self.pfade(), ALL_LISTS, now).unwrap()
    }
}

pub fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

pub fn rechne(challenge: &str, bits: u8) -> u64 {
    (0..)
        .find(|&n| nullbits(challenge, n) >= u32::from(bits))
        .unwrap()
}

pub fn kontakt(d: &Dienst, von: &str, automation: bool, jetzt: u64) -> Result<Ausgabe, Ablehnung> {
    let anfrage = Anfrage {
        sitekey: "sk_kontakt_0001",
        action: "kontakt",
        automation,
    };
    d.aufgabe(&anfrage, Some(ORIGIN_KONTAKT), ip(von), jetzt)
}

pub fn partner(d: &Dienst, von: &str, jetzt: u64) -> Result<Ausgabe, Ablehnung> {
    let anfrage = Anfrage {
        sitekey: "sk_partner_0002",
        action: "kontakt",
        automation: false,
    };
    d.aufgabe(&anfrage, Some(ORIGIN_PARTNER), ip(von), jetzt)
}

/// Aufgabe holen und 2 s später lösen.
pub fn token(d: &Dienst, jetzt: u64) -> String {
    let a = kontakt(d, "198.51.100.1", false, jetzt).unwrap();
    d.loese(
        &a.challenge,
        rechne(&a.challenge, a.bits),
        ip("198.51.100.1"),
        jetzt + 2000,
    )
        .unwrap()
}
