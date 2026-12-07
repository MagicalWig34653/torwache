//! Prüfbibliothek: Aufgabe, Lösung, Token, Verbrauchsliste. Ohne Netzwerk.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grund {
    Abgelaufen,
    Verbraucht,
    FalschSigniert,
    FalscheAktion,
    FalschesSecret,
    VorStart,
    ZuFrueh,
    FalscheLoesung,
    NichtVerfuegbar,
}

impl Grund {
    pub fn kennung(self) -> &'static str {
        todo!()
    }
}

pub struct Vorgabe<'a> {
    pub sitekey: &'a str,
    pub action: &'a str,
    pub host: &'a str,
    pub bits: u8,
    pub mindestalter_ms: u64,
}

#[derive(Debug)]
pub struct Bestaetigung {
    pub hostname: String,
    pub action: String,
    pub ausgestellt_ms: u64,
}

pub fn nullbits(_aufgabe: &str, _nonce: u64) -> u32 {
    todo!()
}

pub struct Schluessel;

impl Schluessel {
    pub fn neu(_bytes: &[u8]) -> Option<Self> {
        todo!()
    }

    pub fn aufgabe(&self, _v: &Vorgabe, _zufall: [u8; 16], _jetzt_ms: u64) -> String {
        todo!()
    }

    pub fn loesen(&self, _aufgabe: &str, _nonce: u64, _jetzt_ms: u64) -> Result<String, Grund> {
        todo!()
    }

    pub fn einloesen<'s>(
        &self,
        _token: &str,
        _secret: &[u8],
        _action: &str,
        _secret_von: impl Fn(&str) -> Option<&'s [u8]>,
        _liste: &mut Verbrauchsliste,
        _jetzt_ms: u64,
    ) -> Result<Bestaetigung, Grund> {
        todo!()
    }
}

pub struct Verbrauchsliste;

impl Verbrauchsliste {
    pub fn oeffnen(_pfad: &Path, _hoechstens: usize, _jetzt_ms: u64) -> Self {
        todo!()
    }
}
