//! Verbrauchte Tokens: im Speicher und in einer kleinen Datei, geschrieben vor der Antwort.
//!
//! Aufbau: Kopfzeile `torwache-verbrauch 1 <nicht_vor_ms>`, dann je Zeile `<id> <bis_ms>`.
//! Nur für **eine** Instanz.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::Grund;

const KOPF: &str = "torwache-verbrauch 1 ";

pub struct Verbrauchsliste {
    pfad: PathBuf,
    hoechstens: usize,
    eintraege: HashMap<String, u64>,
    /// Aufgaben von davor werden abgelehnt; steht in der Datei, damit es Neustarts übersteht.
    nicht_vor_ms: u64,
    /// Eintragszeilen in der Datei, auch abgelaufene.
    zeilen: usize,
    neu_schreiben: bool,
}

impl Verbrauchsliste {
    /// Liest die Datei und lässt Abgelaufenes weg. Fehlt sie oder ist sie unlesbar, gilt
    /// nichts von vor `jetzt_ms`. Ob sie beschreibbar ist, zeigt sich beim Einlösen.
    pub fn oeffnen(pfad: &Path, hoechstens: usize, jetzt_ms: u64) -> Self {
        let (nicht_vor_ms, mut eintraege) = std::fs::read_to_string(pfad)
            .ok()
            .and_then(|inhalt| lies(&inhalt))
            .unwrap_or_else(|| (jetzt_ms, HashMap::new()));
        eintraege.retain(|_, bis| *bis > jetzt_ms);
        let mut liste = Self {
            pfad: pfad.into(),
            hoechstens,
            eintraege,
            nicht_vor_ms,
            zeilen: 0,
            neu_schreiben: true,
        };
        // Scheitert das, versucht es das nächste Einlösen erneut und meldet den Fehler.
        let _ = liste.schreibe_alles();
        liste
    }

    pub(crate) fn verbrauche(
        &mut self,
        id: &str,
        aufgabe_ms: u64,
        bis_ms: u64,
        jetzt_ms: u64,
    ) -> Result<(), Grund> {
        if aufgabe_ms < self.nicht_vor_ms {
            return Err(Grund::VorStart);
        }
        if self.eintraege.contains_key(id) {
            return Err(Grund::Verbraucht);
        }
        if self.eintraege.len() >= self.hoechstens {
            self.eintraege.retain(|_, bis| *bis > jetzt_ms);
            if self.eintraege.len() >= self.hoechstens {
                return Err(Grund::NichtVerfuegbar);
            }
            self.neu_schreiben = true;
        }
        self.eintraege.insert(id.into(), bis_ms);
        let angehaengt = !self.neu_schreiben
            && self.zeilen < self.hoechstens.saturating_mul(2)
            && self.haenge_an(id, bis_ms).is_ok();
        // Nach einem Fehler beim Anhängen kann eine halbe Zeile dastehen: dann alles neu.
        if !angehaengt && self.schreibe_alles().is_err() {
            self.eintraege.remove(id);
            self.neu_schreiben = true;
            return Err(Grund::NichtVerfuegbar);
        }
        Ok(())
    }

    fn haenge_an(&mut self, id: &str, bis_ms: u64) -> io::Result<()> {
        // ohne `create`: eine verschwundene Datei braucht wieder eine Kopfzeile
        let mut datei = OpenOptions::new().append(true).open(&self.pfad)?;
        datei.write_all(format!("{id} {bis_ms}\n").as_bytes())?;
        datei.sync_data()?;
        self.zeilen += 1;
        Ok(())
    }

    /// Ersetzt die Datei in einem Schritt.
    fn schreibe_alles(&mut self) -> io::Result<()> {
        let mut inhalt = format!("{KOPF}{}\n", self.nicht_vor_ms);
        for (id, bis) in &self.eintraege {
            inhalt.push_str(&format!("{id} {bis}\n"));
        }
        let mut neu = self.pfad.clone().into_os_string();
        neu.push(".neu");
        let mut datei = File::create(&neu)?;
        datei.write_all(inhalt.as_bytes())?;
        datei.sync_all()?;
        std::fs::rename(&neu, &self.pfad)?;
        let ordner = self.pfad.parent().filter(|o| !o.as_os_str().is_empty());
        File::open(ordner.unwrap_or(Path::new(".")))?.sync_all()?;
        self.zeilen = self.eintraege.len();
        self.neu_schreiben = false;
        Ok(())
    }
}

/// `None` heißt unlesbar. Eine letzte Zeile ohne Zeilenende stammt von einem Absturz mitten im
/// Schreiben; für sie wurde nie Erfolg gemeldet.
fn lies(inhalt: &str) -> Option<(u64, HashMap<String, u64>)> {
    let ganz = &inhalt[..inhalt.rfind('\n')?];
    let mut zeilen = ganz.split('\n');
    let nicht_vor = zeilen.next()?.strip_prefix(KOPF)?.parse().ok()?;
    let mut eintraege = HashMap::new();
    for zeile in zeilen {
        let (id, bis) = zeile.split_once(' ')?;
        eintraege.insert(id.into(), bis.parse().ok()?);
    }
    Some((nicht_vor, eintraege))
}
