//! Prüfbibliothek: Aufgabe, Lösung, Token, Verbrauchsliste. Ohne Netzwerk.
//!
//! Aufgabe und Token haben die Form `base64url(JSON).base64url(HMAC-SHA-256)`. Die Signatur
//! läuft über `"<art>.<erster Teil>"`, damit eine Aufgabe nie als Token gilt. Alle Zeiten sind
//! Millisekunden seit 1970; die Uhr und den Zufall liefert der Aufrufer. Feste Beispiele, die
//! auch das Widget nutzt, stehen in `testvektoren/pruefung.json`.

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

pub mod einstellungen;
pub mod ip_list;
mod liste;

pub use liste::Verbrauchsliste;

const AUFGABE_GILT_MS: u64 = 300_000;
const TOKEN_GILT_MS: u64 = 300_000;

/// Warum etwas abgelehnt wurde. Nach außen geht nur [`Grund::kennung`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grund {
    Abgelaufen,
    Verbraucht,
    FalschSigniert,
    FalscheAktion,
    FalschesSecret,
    /// Von vor dem Start ohne lesbare Verbrauchsdatei.
    VorStart,
    ZuFrueh,
    FalscheLoesung,
    /// Verbrauchsdatei nicht beschreibbar oder Liste voll: kein Urteil über das Token.
    NichtVerfuegbar,
}

impl Grund {
    pub fn kennung(self) -> &'static str {
        match self {
            Grund::Abgelaufen => "expired",
            Grund::Verbraucht => "used",
            Grund::FalschSigniert => "bad_signature",
            Grund::FalscheAktion => "wrong_action",
            Grund::FalschesSecret => "bad_secret",
            Grund::VorStart => "before_start",
            Grund::ZuFrueh => "too_early",
            Grund::FalscheLoesung => "bad_solution",
            Grund::NichtVerfuegbar => "unavailable",
        }
    }
}

/// Was in eine neue Aufgabe eingeht. `bits` und `mindestalter_ms` kommen aus den Einstellungen
/// der Einbindung; `mindestalter_ms = 0` heißt aus.
pub struct Vorgabe<'a> {
    pub sitekey: &'a str,
    pub action: &'a str,
    pub host: &'a str,
    pub bits: u8,
    pub mindestalter_ms: u64,
}

/// Angaben zu einem angenommenen Token.
#[derive(Debug)]
pub struct Bestaetigung {
    pub hostname: String,
    pub action: String,
    /// Wann das Token ausgestellt wurde.
    pub ausgestellt_ms: u64,
}

// Die kurzen Feldnamen und ihre Reihenfolge sind Teil der Testvektoren.
#[derive(Serialize, Deserialize)]
struct Aufgabe {
    z: String,
    s: String,
    a: String,
    h: String,
    b: u8,
    m: u64,
    t: u64,
    e: u64,
}

#[derive(Serialize, Deserialize)]
struct Token {
    /// Zufallswert der Aufgabe: eine gelöste Aufgabe wird höchstens einmal angenommen.
    z: String,
    s: String,
    a: String,
    h: String,
    /// Ausstellzeit der Aufgabe.
    t: u64,
    i: u64,
    e: u64,
    /// So lange bleibt `z` in der Verbrauchsliste: länger als jedes Token dieser Aufgabe gilt.
    l: u64,
}

/// Führende Nullbits von SHA-256 über `"<aufgabe>:<nonce>"`.
pub fn nullbits(aufgabe: &str, nonce: u64) -> u32 {
    let hash = Sha256::digest(format!("{aufgabe}:{nonce}"));
    let mut bits = 0;
    for byte in hash {
        bits += byte.leading_zeros();
        if byte != 0 {
            break;
        }
    }
    bits
}

/// Signaturschlüssel des Dienstes.
pub struct Schluessel(Hmac<Sha256>);

impl Schluessel {
    /// `None`, wenn der Schlüssel kürzer als 32 Bytes ist.
    pub fn neu(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 32 {
            return None;
        }
        Hmac::new_from_slice(bytes).ok().map(Self)
    }

    /// Stellt eine Aufgabe aus. `zufall` muss je Aufgabe neu und unvorhersehbar sein.
    pub fn aufgabe(&self, v: &Vorgabe, zufall: [u8; 16], jetzt_ms: u64) -> String {
        let aufgabe = Aufgabe {
            z: zufall.iter().map(|b| format!("{b:02x}")).collect(),
            s: v.sitekey.into(),
            a: v.action.into(),
            h: v.host.into(),
            b: v.bits,
            m: v.mindestalter_ms,
            t: jetzt_ms,
            e: jetzt_ms + AUFGABE_GILT_MS,
        };
        self.signiere("aufgabe", &aufgabe)
    }

    /// Für welche Einbindung die Aufgabe ausgestellt wurde; `None` bei falscher Signatur.
    pub fn sitekey_von(&self, aufgabe: &str) -> Option<String> {
        self.lies::<Aufgabe>("aufgabe", aufgabe).ok().map(|a| a.s)
    }

    /// Prüft die Lösung und stellt das Token aus.
    pub fn loesen(&self, aufgabe: &str, nonce: u64, jetzt_ms: u64) -> Result<String, Grund> {
        let a: Aufgabe = self.lies("aufgabe", aufgabe)?;
        if jetzt_ms >= a.e {
            return Err(Grund::Abgelaufen);
        }
        if jetzt_ms < a.t + a.m {
            return Err(Grund::ZuFrueh);
        }
        if nullbits(aufgabe, nonce) < u32::from(a.b) {
            return Err(Grund::FalscheLoesung);
        }
        let token = Token {
            z: a.z,
            s: a.s,
            a: a.a,
            h: a.h,
            t: a.t,
            i: jetzt_ms,
            e: jetzt_ms + TOKEN_GILT_MS,
            l: a.e + TOKEN_GILT_MS,
        };
        Ok(self.signiere("token", &token))
    }

    /// Prüft ein Token und verbraucht es. Nur ein angenommenes Token wird verbraucht.
    ///
    /// `secret_von` liefert das Secret der Einbindung zum `sitekey` im Token.
    pub fn einloesen<'s>(
        &self,
        token: &str,
        secret: &[u8],
        action: &str,
        secret_von: impl Fn(&str) -> Option<&'s [u8]>,
        liste: &mut Verbrauchsliste,
        jetzt_ms: u64,
    ) -> Result<Bestaetigung, Grund> {
        let t: Token = self.lies("token", token)?;
        if !secret_von(&t.s).is_some_and(|richtig| self.gleich(secret, richtig)) {
            return Err(Grund::FalschesSecret);
        }
        if t.a != action {
            return Err(Grund::FalscheAktion);
        }
        if jetzt_ms >= t.e {
            return Err(Grund::Abgelaufen);
        }
        liste.verbrauche(&t.z, t.t, t.l, jetzt_ms)?;
        Ok(Bestaetigung {
            hostname: t.h,
            action: t.a,
            ausgestellt_ms: t.i,
        })
    }

    fn mac(&self, daten: &[&[u8]]) -> Hmac<Sha256> {
        let mut mac = self.0.clone();
        for teil in daten {
            mac.update(teil);
        }
        mac
    }

    /// Vergleich in gleichbleibender Zeit.
    fn gleich(&self, a: &[u8], b: &[u8]) -> bool {
        let soll = self.mac(&[b]).finalize().into_bytes();
        self.mac(&[a]).verify_slice(&soll).is_ok()
    }

    fn signiere(&self, art: &str, daten: &impl Serialize) -> String {
        let json = serde_json::to_vec(daten).expect("nur Texte und Zahlen");
        let inhalt = B64.encode(json);
        let mac = self.mac(&[art.as_bytes(), b".", inhalt.as_bytes()]);
        format!("{inhalt}.{}", B64.encode(mac.finalize().into_bytes()))
    }

    fn lies<T: DeserializeOwned>(&self, art: &str, signiert: &str) -> Result<T, Grund> {
        let falsch = Grund::FalschSigniert;
        let (inhalt, signatur) = signiert.split_once('.').ok_or(falsch)?;
        let signatur = B64.decode(signatur).map_err(|_| falsch)?;
        self.mac(&[art.as_bytes(), b".", inhalt.as_bytes()])
            .verify_slice(&signatur)
            .map_err(|_| falsch)?;
        let json = B64.decode(inhalt).map_err(|_| falsch)?;
        serde_json::from_slice(&json).map_err(|_| falsch)
    }
}
