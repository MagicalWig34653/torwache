//! Kern des Dienstes mit gestellter Uhr: Rate, Einstellungen, Neuladen, Neustart, Ablauf.

mod gemeinsam;

use dienst::{Ablehnung, Anfrage, Dienst};
use gemeinsam::*;
use pruefung::Grund;

fn annahme(d: &Dienst, token: &str, jetzt: u64) -> Result<(), Grund> {
    d.pruefe(SECRET_KONTAKT, token, "kontakt", jetzt)
        .map(|_| ())
}

#[test]
fn ganzer_weg_nennt_host_aktion_und_zeit() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    let t = token(&d, T);
    let b = d.pruefe(SECRET_KONTAKT, &t, "kontakt", T + 3000).unwrap();
    assert_eq!(
        (b.hostname.as_str(), b.action.as_str(), b.ausgestellt_ms),
        ("www.example.org", "kontakt", T + 2000)
    );
}

#[test]
fn sitekey_origin_und_action_werden_geprueft() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    let mit = |sitekey: &str, action: &str, origin: Option<&str>| {
        let anfrage = Anfrage {
            sitekey,
            action,
            automation: false,
        };
        d.aufgabe(&anfrage, origin, ip("198.51.100.1"), T)
            .map(|_| ())
    };
    let ok = Some(ORIGIN_KONTAKT);
    assert_eq!(
        mit("sk_fremd", "kontakt", ok),
        Err(Ablehnung::UnbekannterSitekey)
    );
    for origin in [
        None,
        Some("null"),
        Some("www.example.org"),
        Some("https://example.org"),
        Some("https://www.example.org.example.com"),
        Some(ORIGIN_PARTNER),
    ] {
        assert_eq!(
            mit("sk_kontakt_0001", "kontakt", origin),
            Err(Ablehnung::FalscherOrigin),
            "{origin:?}"
        );
    }
    let lang = "a".repeat(65);
    for action in ["", lang.as_str()] {
        assert_eq!(
            mit("sk_kontakt_0001", action, ok),
            Err(Ablehnung::UngueltigeAnfrage)
        );
    }
    assert_eq!(
        mit(
            "sk_kontakt_0001",
            "kontakt",
            Some("https://WWW.example.org:8443")
        ),
        Ok(())
    );
}

#[test]
fn rate_erschwert_ab_40_und_lehnt_ab_128_ab_je_einbindung_und_ip() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    for n in 1..128 {
        let bits = kontakt(&d, "198.51.100.7", false, T + n).unwrap().bits;
        assert_eq!(bits, if n < 40 { 10 } else { 12 }, "Aufgabe {n}");
    }
    assert_eq!(
        kontakt(&d, "198.51.100.7", false, T + 100_001),
        Err(Ablehnung::Rate { retry_after_s: 200 })
    );
    // andere IP und andere Einbindung zählen für sich
    assert_eq!(
        kontakt(&d, "198.51.100.8", false, T + 200).unwrap().bits,
        10
    );
    for _ in 1..120 {
        assert_eq!(partner(&d, "198.51.100.7", T + 200).unwrap().bits, 10);
    }
    assert_eq!(partner(&d, "198.51.100.7", T + 200).unwrap().bits, 12);
    assert_eq!(d.zaehler()["partner"]["rate_raised"], 1);
    // neues Fenster, abgelehnte Anfragen haben es nicht verlängert
    assert_eq!(
        kontakt(&d, "198.51.100.7", false, T + 300_001)
            .unwrap()
            .bits,
        10
    );
}

#[test]
fn rate_zaehlt_ipv6_je_64_netz_und_ipv4_in_ipv6_wie_ipv4() {
    let u = Umgebung::neu(&KONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nrate = { erschweren_ab = 2, ablehnen_ab = 3 }",
    ));
    let d = u.dienst();
    let bits = |von: &str| kontakt(&d, von, false, T).map(|a| a.bits);
    assert_eq!(bits("2001:db8:1:2::1"), Ok(10));
    assert_eq!(bits("2001:db8:1:2:ffff::9"), Ok(12));
    assert_eq!(bits("2001:db8:1:3::1"), Ok(10));
    assert_eq!(bits("203.0.113.5"), Ok(10));
    assert_eq!(bits("::ffff:203.0.113.5"), Ok(12));
}

#[test]
fn ausnahmeliste_nimmt_von_rate_und_signalen_aus() {
    // Rate und Automationsmerker aus [standard], `partner` ohne eigene Rate
    let konfig = KONFIG
        .replace(
            "pow = { bits = 10 }",
            "pow = { bits = 10 }\nrate = { erschweren_ab = 1, ablehnen_ab = 2 }\n\
             automation = { modus = \"erschweren\" }",
        )
        .replace("rate = { erschweren_ab = 120, ablehnen_ab = 400 }\n", "");
    let u = Umgebung::neu(&konfig);
    let d = u.dienst();
    for _ in 0..5 {
        let anfrage = Anfrage {
            sitekey: "sk_partner_0002",
            action: "kontakt",
            automation: true,
        };
        let a = d.aufgabe(&anfrage, Some(ORIGIN_PARTNER), ip("192.0.2.77"), T);
        assert_eq!(a.map(|a| a.bits), Ok(10));
    }
    assert_eq!(partner(&d, "198.51.100.1", T).map(|a| a.bits), Ok(12));
    assert!(partner(&d, "198.51.100.1", T).is_err());
}

#[test]
fn automation_zuschlag_je_modus_und_zusammen_hoechstens_6_bit() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    assert_eq!(kontakt(&d, "198.51.100.1", true, T).unwrap().bits, 12);
    assert_eq!(d.zaehler()["kontakt"]["automation_hit"], 1);
    assert_eq!(d.zaehler()["kontakt"]["automation_raised"], 1);
    let anfrage = Anfrage {
        sitekey: "sk_partner_0002",
        action: "kontakt",
        automation: true,
    };
    // Standard ist nur zählen
    let a = d.aufgabe(&anfrage, Some(ORIGIN_PARTNER), ip("198.51.100.1"), T);
    assert_eq!(a.unwrap().bits, 10);
    assert_eq!(d.zaehler()["partner"]["automation_hit"], 1);
    assert_eq!(d.zaehler()["partner"].get("automation_raised"), None);

    u.schreibe_konfig(&KONFIG.replace(
        "automation = { modus = \"erschweren\" }",
        "automation = { modus = \"erschweren\", zuschlag_bits = 6 }\n\
         rate = { erschweren_ab = 1 }",
    ));
    d.lade_neu().unwrap();
    assert_eq!(kontakt(&d, "198.51.100.2", true, T).unwrap().bits, 16);
}

#[test]
fn mindestalter_gilt_und_laesst_sich_abschalten() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    let a = kontakt(&d, "198.51.100.1", false, T).unwrap();
    let nonce = rechne(&a.challenge, a.bits);
    assert_eq!(
        d.loese(&a.challenge, nonce, ip("198.51.100.1"), T + 1499),
        Err(Grund::ZuFrueh)
    );
    assert_eq!(d.zaehler()["kontakt"]["too_early"], 1);
    assert!(
        d.loese(&a.challenge, nonce, ip("198.51.100.1"), T + 1500)
            .is_ok()
    );
    assert_eq!(d.gesund()["kontakt"], "ok");

    u.schreibe_konfig(&KONFIG.replace(
        "automation = { modus = \"erschweren\" }",
        "mindestalter = { modus = \"aus\" }",
    ));
    d.lade_neu().unwrap();
    assert_eq!(d.gesund()["kontakt"], "abweichend");
    assert_eq!(d.gesund()["partner"], "ok");
    let a = kontakt(&d, "198.51.100.1", false, T).unwrap();
    assert!(
        d.loese(
            &a.challenge,
            rechne(&a.challenge, a.bits),
            ip("198.51.100.1"),
            T
        )
        .is_ok()
    );
}

#[test]
fn neuladen_mit_kaputter_datei_behaelt_die_letzte_gute() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    let offen = token(&d, T);
    let neu = KONFIG.replace("bits = 10", "bits = 11");
    for (kaputt, woran) in [
        (neu.replace("bits = 11", "bits = 99"), "pow.bits"),
        (neu.replace("[standard]", "[standart]"), "standart"),
        (neu.replace("/partner_secret", "/fehlt"), "fehlt"),
        ("".into(), "keine Einbindung"),
    ] {
        u.schreibe_konfig(&kaputt);
        let fehler = d.lade_neu().unwrap_err();
        assert!(fehler.contains(woran), "{fehler}");
        assert_eq!(kontakt(&d, "198.51.100.1", false, T).unwrap().bits, 10);
    }
    u.schreibe_konfig(&neu);
    d.lade_neu().unwrap();
    assert_eq!(kontakt(&d, "198.51.100.1", false, T).unwrap().bits, 11);
    assert_eq!(annahme(&d, &offen, T + 3000), Ok(()));
}

#[test]
fn neue_werte_gelten_nur_fuer_neue_aufgaben() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    let alt = kontakt(&d, "198.51.100.1", false, T).unwrap();
    u.schreibe_konfig(&KONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 20 }\nmindestalter = { sekunden = 5 }",
    ));
    d.lade_neu().unwrap();
    let nonce = rechne(&alt.challenge, alt.bits);
    let t = d
        .loese(&alt.challenge, nonce, ip("198.51.100.1"), T + 2000)
        .unwrap();
    assert_eq!(annahme(&d, &t, T + 3000), Ok(()));
}

#[test]
fn neustart_zwischen_loesen_und_absenden_und_nie_zweimal() {
    let u = Umgebung::neu(KONFIG);
    let t = token(&u.dienst(), T);
    let zweiter = u.dienst();
    assert_eq!(annahme(&zweiter, &t, T + 10_000), Ok(()));
    assert_eq!(annahme(&zweiter, &t, T + 10_001), Err(Grund::Verbraucht));
    assert_eq!(annahme(&u.dienst(), &t, T + 20_000), Err(Grund::Verbraucht));
}

#[test]
fn ohne_verbrauchsdatei_gilt_nichts_von_vor_dem_start() {
    let u = Umgebung::neu(KONFIG);
    let t = token(&u.dienst(), T);
    std::fs::remove_file(u.pfad("verbrauch")).unwrap();
    let d = Dienst::start(u.pfade(), &[], T + 5000).unwrap();
    assert_eq!(annahme(&d, &t, T + 6000), Err(Grund::VorStart));
    assert_eq!(annahme(&d, &token(&d, T + 6000), T + 9000), Ok(()));
}

#[test]
fn nicht_beschreibbare_verbrauchsdatei_ist_kein_urteil_ueber_das_token() {
    let u = Umgebung::neu(KONFIG);
    let mut pfade = u.pfade();
    pfade.verbrauch = u.pfad("gibt-es-nicht/verbrauch");
    let d = Dienst::start(pfade, &[], T - 1).unwrap();
    assert_eq!(
        annahme(&d, &token(&d, T), T + 3000),
        Err(Grund::NichtVerfuegbar)
    );
}

#[test]
fn ablauf_und_fremde_einbindung() {
    let u = Umgebung::neu(KONFIG);
    let d = u.dienst();
    let a = kontakt(&d, "198.51.100.1", false, T).unwrap();
    let nonce = rechne(&a.challenge, a.bits);
    assert_eq!(
        d.loese(&a.challenge, nonce, ip("198.51.100.1"), T + 300_000),
        Err(Grund::Abgelaufen)
    );
    let t = token(&d, T);
    assert_eq!(annahme(&d, &t, T + 302_000), Err(Grund::Abgelaufen));
    assert_eq!(
        d.pruefe(SECRET_PARTNER, &t, "kontakt", T + 3000)
            .unwrap_err(),
        Grund::FalschesSecret
    );
    assert_eq!(
        d.pruefe(SECRET_KONTAKT, &t, "anderes", T + 3000)
            .unwrap_err(),
        Grund::FalscheAktion
    );
    assert_eq!(annahme(&d, &t, T + 3000), Ok(()));
    let z = d.zaehler();
    assert_eq!(z["kontakt"]["ok"], 1);
    // einmal beim Lösen, einmal beim Prüfen
    assert_eq!(z["kontakt"]["expired"], 2);
    assert_eq!(z["kontakt"]["bad_secret"], 1);
    assert_eq!(z["kontakt"]["wrong_action"], 1);
}

#[test]
fn start_scheitert_mit_klarer_meldung() {
    let u = Umgebung::neu(KONFIG);
    let fehler = |u: &Umgebung| Dienst::start(u.pfade(), &[], T).err().unwrap();
    u.schreibe("schluessel", "zu kurz");
    assert!(fehler(&u).contains("32 Bytes"));
    u.schreibe("schluessel", &"k".repeat(32));
    u.schreibe("partner_secret", "kurz");
    let f = fehler(&u);
    assert!(f.contains("partner") && f.contains("16"), "{f}");
    assert!(!f.contains("kurz\n"));
}

#[test]
fn die_beispieldatei_passt_zum_jetzigen_dienst() {
    let toml = include_str!("../../../beispiel/torwache.toml");
    pruefung::einstellungen::lade(toml, ALL_LISTS).unwrap();
}
