//! Aufgabe, Lösung, Token gegen die festen Vektoren in `testvektoren/pruefung.json`.

use pruefung::{Grund, Schluessel, Verbrauchsliste, Vorgabe, nullbits};
use serde_json::Value;

fn vektoren() -> Value {
    serde_json::from_str(include_str!("../../../testvektoren/pruefung.json")).unwrap()
}

fn text<'a>(v: &'a Value, feld: &str) -> &'a str {
    v[feld].as_str().unwrap()
}

fn zahl(v: &Value, feld: &str) -> u64 {
    v[feld].as_u64().unwrap()
}

fn schluessel(v: &Value) -> Schluessel {
    Schluessel::neu(text(v, "schluessel").as_bytes()).unwrap()
}

#[test]
fn aufgabe_entspricht_dem_vektor() {
    let v = vektoren();
    let g = &v["vorgabe"];
    let vorgabe = Vorgabe {
        sitekey: text(g, "sitekey"),
        action: text(g, "action"),
        host: text(g, "host"),
        bits: zahl(g, "bits") as u8,
        mindestalter_ms: zahl(g, "mindestalter_ms"),
    };
    let zufall = std::array::from_fn(|i| i as u8);
    let aufgabe = schluessel(&v).aufgabe(&vorgabe, zufall, zahl(&v, "ausgestellt_ms"));
    assert_eq!(aufgabe, text(&v, "aufgabe"));
}

#[test]
fn nullbits_wie_im_vektor() {
    let v = vektoren();
    assert_eq!(
        u64::from(nullbits(text(&v, "aufgabe"), zahl(&v, "nonce"))),
        zahl(&v, "nonce_nullbits")
    );
}

#[test]
fn loesen_nach_vektoren() {
    let v = vektoren();
    let s = schluessel(&v);
    for fall in v["loesen"].as_array().unwrap() {
        let ergebnis = s.loesen(
            text(fall, "aufgabe"),
            zahl(fall, "nonce"),
            zahl(fall, "jetzt_ms"),
        );
        let name = text(fall, "name");
        match fall["grund"].as_str() {
            None => assert!(ergebnis.is_ok(), "{name}: {ergebnis:?}"),
            Some(g) => assert_eq!(ergebnis.map_err(Grund::kennung), Err(g), "{name}"),
        }
    }
    let token = s.loesen(
        text(&v, "aufgabe"),
        zahl(&v, "nonce"),
        zahl(&v, "geloest_ms"),
    );
    assert_eq!(token.unwrap(), text(&v, "token"));
}

#[test]
fn einloesen_nach_vektoren() {
    let v = vektoren();
    let s = schluessel(&v);
    for fall in v["einloesen"].as_array().unwrap() {
        let name = text(fall, "name");
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("verbrauch");
        // vorhandene, leere Liste: sonst gälte "before_start"
        std::fs::write(&pfad, "torwache-verbrauch 1 0\n").unwrap();
        let mut liste = Verbrauchsliste::oeffnen(&pfad, 10, zahl(fall, "jetzt_ms"));
        let ergebnis = s.einloesen(
            text(fall, "token"),
            text(fall, "secret").as_bytes(),
            text(fall, "action"),
            |sitekey| (sitekey == "sk_test_0001").then_some(b"geheim-kontakt".as_slice()),
            &mut liste,
            zahl(fall, "jetzt_ms"),
        );
        match fall["grund"].as_str() {
            None => {
                let b = ergebnis.expect(name);
                assert_eq!(b.hostname, "www.example.org");
                assert_eq!(b.action, "kontakt");
                assert_eq!(b.ausgestellt_ms, zahl(&v, "geloest_ms"));
            }
            Some(g) => assert_eq!(ergebnis.err().map(Grund::kennung), Some(g), "{name}"),
        }
    }
}

#[test]
fn kurzer_signaturschluessel_wird_abgelehnt() {
    assert!(Schluessel::neu(&[7; 31]).is_none());
    assert!(Schluessel::neu(&[7; 32]).is_some());
}
