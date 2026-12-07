//! Einstellungen je Einbindung.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpListe {
    Tor,
    SpamhausDrop,
    Rechenzentren,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modus {
    Aus,
    Zaehlen,
    Erschweren,
}

#[derive(Debug, Clone, Copy)]
pub struct Signal {
    pub modus: Wert<Modus>,
    pub zuschlag_bits: Wert<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Netz {
    pub adresse: IpAddr,
    pub praefix: u8,
}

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
    pub fn abweichend(&self) -> bool {
        todo!()
    }
}

#[derive(Debug)]
pub struct Konfigfehler(String);

impl std::fmt::Display for Konfigfehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn lade(
    _toml: &str,
    _geladen: &[IpListe],
) -> Result<BTreeMap<String, Einbindung>, Konfigfehler> {
    todo!()
}
