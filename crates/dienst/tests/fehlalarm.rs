//! Fehlalarm-Budget (KONZEPT.md Abschnitt 7): ehrlicher Ablauf, **null** Ablehnungen. Läuft mit
//! den Standardwerten und mit jeder Beispieldatei des Repos. Der Teil im echten Browser
//! (Chromium, Firefox, WebKit) kommt mit dem Widget (Paket 4).

mod gemeinsam;

use std::path::Path;

use dienst::{Anfrage, Dienst, Pfade};
use gemeinsam::*;
use pruefung::einstellungen;

/// The visitor is on every list: a list must never reject.
const VISITOR: &str = "9.9.9.20";

const STANDARDWERTE: &str = r#"
[einbindung.kontakt]
sitekey = "sk_kontakt_0001"
secret_datei = "/run/secrets/kontakt_secret"
hosts = ["www.example.org"]
"#;

/// 20 Besucher hinter einer IP, 15 Minuten offene Formulare: Erneuern nach 4 Minuten, Absenden
/// zu beliebiger Zeit (auch kurz vor Ablauf), dazwischen Neuladen. Einmal ohne Neustart (die Rate
/// zählt über die ganze Zeit), einmal mit Neustarts zwischen Lösen und Absenden.
fn lauf(wo: &str, toml: &str) {
    besucher_hinter_einer_ip(wo, toml, false);
    besucher_hinter_einer_ip(wo, toml, true);
}

fn besucher_hinter_einer_ip(wo: &str, toml: &str, neustarts: bool) {
    let dir = tempfile::tempdir().unwrap();
    let ordner = dir.path().to_str().unwrap();
    let toml = toml.replace("/run/secrets", ordner);
    let pfad = |n: &str| dir.path().join(n);
    std::fs::write(pfad("torwache.toml"), &toml).unwrap();
    std::fs::write(pfad("schluessel"), [7u8; 32]).unwrap();
    let einbindungen = einstellungen::lade(&toml, ALL_LISTS).unwrap();
    for e in einbindungen.values() {
        std::fs::write(&e.secret_datei, SECRET_KONTAKT).unwrap();
    }
    let start = |jetzt| {
        let pfade = Pfade {
            konfig: pfad("torwache.toml"),
            schluessel: pfad("schluessel"),
            verbrauch: pfad("verbrauch"),
            lists: pfad("lists"),
        };
        Dienst::start(pfade, ALL_LISTS, jetzt).unwrap()
    };

    for e in einbindungen.values() {
        let host = &e.hosts.wert[0];
        let origin = format!("https://{host}");
        // (Zeit, Besucher): je Besucher Aufgaben bei 0, 4, 8, 12 Minuten
        let mut plan: Vec<(u64, u64)> = (0..20u64)
            .flat_map(|b| (0..4u64).map(move |i| (T + b * 1000 + i * 240_000, b)))
            .collect();
        plan.sort_unstable();
        let mut d = start(T);
        for list in ALL_LISTS {
            d.update_list(*list, &[list_of(20_000, &[VISITOR])], T)
                .unwrap();
        }
        for (nummer, (jetzt, besucher)) in plan.into_iter().enumerate() {
            let anfrage = Anfrage {
                sitekey: &e.sitekey,
                action: "kontakt",
                automation: false,
            };
            let a = d
                .aufgabe(&anfrage, Some(&origin), ip(VISITOR), jetzt)
                .unwrap_or_else(|f| panic!("{wo}: Aufgabe {nummer} abgelehnt: {f:?}"));
            let token = d
                .loese(
                    &a.challenge,
                    rechne(&a.challenge, a.bits),
                    ip(VISITOR),
                    jetzt + 5000,
                )
                .unwrap_or_else(|f| panic!("{wo}: Lösung {nummer} abgelehnt: {f:?}"));
            if neustarts && nummer % 17 == 5 {
                d = start(jetzt + 6000);
            }
            if nummer % 13 == 3 {
                d.lade_neu().unwrap();
            }
            // bis 299 s nach dem Ausstellen
            let absenden = jetzt + 5000 + 1000 + (besucher * 15_700) % 298_001;
            d.pruefe(SECRET_KONTAKT, &token, "kontakt", absenden)
                .unwrap_or_else(|f| panic!("{wo}: Absenden {nummer} abgelehnt: {f:?}"));
        }
    }
}

#[test]
fn standardwerte_lehnen_nie_ab() {
    lauf("Standardwerte", STANDARDWERTE);
}

#[test]
fn jede_beispieldatei_lehnt_nie_ab() {
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut geprueft = 0;
    for ordner in ["beispiel", "testvektoren"] {
        for eintrag in std::fs::read_dir(wurzel.join(ordner)).unwrap() {
            let datei = eintrag.unwrap().path();
            if datei.extension().is_some_and(|e| e == "toml") {
                lauf(
                    &datei.display().to_string(),
                    &std::fs::read_to_string(&datei).unwrap(),
                );
                geprueft += 1;
            }
        }
    }
    assert!(geprueft >= 2, "Beispieldateien fehlen");
}
