//! Ganzer Weg mit echter Verbrauchsdatei: Aufgabe, Rechnen, Token, Einlösen, Neustart.

use std::path::Path;

use pruefung::{Grund, Schluessel, Verbrauchsliste, Vorgabe, nullbits};

const SECRET: &[u8] = b"geheim-e2e";
const T: u64 = 1_800_000_000_000;

fn schluessel() -> Schluessel {
    Schluessel::neu(&[42; 32]).unwrap()
}

fn aufgabe(zufall: u8, jetzt: u64) -> String {
    let vorgabe = Vorgabe {
        sitekey: "sk_e2e",
        action: "kontakt",
        host: "www.example.org",
        bits: 10,
        mindestalter_ms: 1500,
    };
    schluessel().aufgabe(&vorgabe, [zufall; 16], jetzt)
}

/// Rechnet wie der Web Worker und holt das Token.
fn token(aufgabe: &str, jetzt: u64) -> String {
    let nonce = (0..).find(|&n| nullbits(aufgabe, n) >= 10).unwrap();
    schluessel().loesen(aufgabe, nonce, jetzt).unwrap()
}

fn einloesen(liste: &mut Verbrauchsliste, token: &str, jetzt: u64) -> Result<(), Grund> {
    schluessel()
        .einloesen(token, SECRET, "kontakt", |_| Some(SECRET), liste, jetzt)
        .map(|_| ())
}

fn vorhandene_liste(pfad: &Path) {
    std::fs::write(pfad, "torwache-verbrauch 1 0\n").unwrap();
}

#[test]
fn token_gilt_nach_neustart_genau_einmal() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("verbrauch");
    vorhandene_liste(&pfad);
    let (erstes, zweites) = (
        token(&aufgabe(1, T), T + 2000),
        token(&aufgabe(2, T), T + 2000),
    );

    let mut liste = Verbrauchsliste::oeffnen(&pfad, 10, T + 3000);
    assert_eq!(einloesen(&mut liste, &erstes, T + 3000), Ok(()));
    assert_eq!(
        einloesen(&mut liste, &erstes, T + 3001),
        Err(Grund::Verbraucht)
    );

    let mut neu = Verbrauchsliste::oeffnen(&pfad, 10, T + 4000);
    assert_eq!(
        einloesen(&mut neu, &erstes, T + 4000),
        Err(Grund::Verbraucht)
    );
    assert_eq!(einloesen(&mut neu, &zweites, T + 4000), Ok(()));
}

#[test]
fn eine_rechnung_ergibt_hoechstens_eine_annahme() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("verbrauch");
    vorhandene_liste(&pfad);
    let a = aufgabe(1, T);
    let frueh = token(&a, T + 2000);
    let spaet = token(&a, T + 299_000);
    assert_ne!(frueh, spaet);

    let mut liste = Verbrauchsliste::oeffnen(&pfad, 10, T + 3000);
    assert_eq!(einloesen(&mut liste, &frueh, T + 3000), Ok(()));
    // Das frühe Token ist abgelaufen, die Liste wurde aufgeräumt: das späte bleibt verbraucht.
    let mut neu = Verbrauchsliste::oeffnen(&pfad, 10, T + 400_000);
    assert_eq!(
        einloesen(&mut neu, &spaet, T + 400_000),
        Err(Grund::Verbraucht)
    );
}

#[test]
fn ohne_datei_gilt_nichts_von_vor_dem_start() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("verbrauch");
    let alt = aufgabe(1, T);
    let alt_token = token(&alt, T + 2000);

    let mut liste = Verbrauchsliste::oeffnen(&pfad, 10, T + 5000);
    assert_eq!(
        einloesen(&mut liste, &alt_token, T + 5000),
        Err(Grund::VorStart)
    );
    // auch ein neu geholtes Token zur alten Aufgabe nicht
    assert_eq!(
        einloesen(&mut liste, &token(&alt, T + 6000), T + 6000),
        Err(Grund::VorStart)
    );
    let frisch = token(&aufgabe(2, T + 6000), T + 8000);
    assert_eq!(einloesen(&mut liste, &frisch, T + 8000), Ok(()));

    // die Grenze übersteht den nächsten Neustart
    let mut neu = Verbrauchsliste::oeffnen(&pfad, 10, T + 9000);
    assert_eq!(
        einloesen(&mut neu, &alt_token, T + 9000),
        Err(Grund::VorStart)
    );
}

#[test]
fn unlesbare_datei_gilt_wie_fehlend() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("verbrauch");
    for inhalt in ["Unsinn\n", "torwache-verbrauch 1 0\nkaputte zeile\n"] {
        std::fs::write(&pfad, inhalt).unwrap();
        let mut liste = Verbrauchsliste::oeffnen(&pfad, 10, T + 5000);
        let alt = token(&aufgabe(1, T), T + 2000);
        assert_eq!(
            einloesen(&mut liste, &alt, T + 5000),
            Err(Grund::VorStart),
            "{inhalt:?}"
        );
    }
}

#[test]
fn halbe_letzte_zeile_nach_absturz_schadet_nicht() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("verbrauch");
    std::fs::write(&pfad, "torwache-verbrauch 1 0\n0102").unwrap();
    let mut liste = Verbrauchsliste::oeffnen(&pfad, 10, T + 3000);
    assert_eq!(
        einloesen(&mut liste, &token(&aufgabe(1, T), T + 2000), T + 3000),
        Ok(())
    );
}

#[test]
fn nicht_schreibbar_heisst_nicht_verfuegbar_und_nichts_ist_verbraucht() {
    let dir = tempfile::tempdir().unwrap();
    let ordner = dir.path().join("volume");
    let pfad = ordner.join("verbrauch");
    let mut liste = Verbrauchsliste::oeffnen(&pfad, 10, T); // Ordner fehlt
    let t = token(&aufgabe(1, T + 1), T + 2000);
    assert_eq!(
        einloesen(&mut liste, &t, T + 3000),
        Err(Grund::NichtVerfuegbar)
    );

    std::fs::create_dir(&ordner).unwrap();
    assert_eq!(einloesen(&mut liste, &t, T + 4000), Ok(()));
    let mut neu = Verbrauchsliste::oeffnen(&pfad, 10, T + 5000);
    assert_eq!(einloesen(&mut neu, &t, T + 5000), Err(Grund::Verbraucht));
}

#[test]
fn volle_liste_lehnt_ab_statt_altes_zu_verdraengen() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("verbrauch");
    vorhandene_liste(&pfad);
    let mut liste = Verbrauchsliste::oeffnen(&pfad, 2, T);
    let tokens: Vec<_> = (1..=3).map(|i| token(&aufgabe(i, T), T + 2000)).collect();
    assert_eq!(einloesen(&mut liste, &tokens[0], T + 3000), Ok(()));
    assert_eq!(einloesen(&mut liste, &tokens[1], T + 3000), Ok(()));
    assert_eq!(
        einloesen(&mut liste, &tokens[2], T + 3000),
        Err(Grund::NichtVerfuegbar)
    );
    assert_eq!(
        einloesen(&mut liste, &tokens[0], T + 3000),
        Err(Grund::Verbraucht)
    );

    // nach Ablauf der alten Einträge ist wieder Platz
    let spaeter = T + 700_000;
    let neu = token(&aufgabe(4, spaeter), spaeter + 2000);
    assert_eq!(einloesen(&mut liste, &neu, spaeter + 3000), Ok(()));
}

#[test]
fn datei_waechst_nicht_unbegrenzt() {
    let dir = tempfile::tempdir().unwrap();
    let pfad = dir.path().join("verbrauch");
    vorhandene_liste(&pfad);
    let mut liste = Verbrauchsliste::oeffnen(&pfad, 2, T);
    for i in 0..10u8 {
        let t0 = T + u64::from(i) * 700_000; // jeweils alles davor abgelaufen
        let t = token(&aufgabe(i, t0), t0 + 2000);
        assert_eq!(einloesen(&mut liste, &t, t0 + 3000), Ok(()));
    }
    let zeilen = std::fs::read_to_string(&pfad).unwrap().lines().count();
    assert!(zeilen <= 1 + 2 * 2, "{zeilen} Zeilen");
}
