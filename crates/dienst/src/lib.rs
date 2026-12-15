//! Der Dienst ohne HTTP: Einstellungen laden und neu laden, Aufgaben, Lösungen, Token, Zähler.

pub mod http;
mod rate;

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;

use pruefung::einstellungen::IpListe;
use pruefung::{Bestaetigung, Grund};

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

pub struct Dienst {}

impl Dienst {
    pub fn start(_pfade: Pfade, _geladen: &[IpListe], _jetzt_ms: u64) -> Result<Self, String> {
        todo!()
    }
    pub fn lade_neu(&self) -> Result<(), String> {
        todo!()
    }
    pub fn aufgabe(
        &self,
        _anfrage: &Anfrage,
        _origin: Option<&str>,
        _ip: IpAddr,
        _jetzt_ms: u64,
    ) -> Result<Ausgabe, Ablehnung> {
        todo!()
    }
    pub fn loese(&self, _challenge: &str, _nonce: u64, _jetzt_ms: u64) -> Result<String, Grund> {
        todo!()
    }
    pub fn pruefe(
        &self,
        _secret: &str,
        _token: &str,
        _action: &str,
        _jetzt_ms: u64,
    ) -> Result<Bestaetigung, Grund> {
        todo!()
    }
    pub fn gesund(&self) -> BTreeMap<String, &'static str> {
        todo!()
    }
    pub fn zaehler(&self) -> Zaehler {
        todo!()
    }
}
