//! Auflösung eingebaut → Dienst → Einbindung, je Feld (KONZEPT.md Abschnitt 6).

use std::net::IpAddr;

use pruefung::einstellungen::{Einbindung, Herkunft, IpListe, Modus, Netz, Wert, lade};

const ALLE: &[IpListe] = &[IpListe::Tor, IpListe::SpamhausDrop, IpListe::Rechenzentren];
const BEISPIEL: &str = include_str!("../../../testvektoren/einstellungen-beispiel.toml");
const MINIMAL: &str = r#"
[einbindung.x]
sitekey = "sk_x"
secret_datei = "/run/secrets/x"
hosts = ["x.example.org"]
"#;

fn wert<T>(wert: T, herkunft: Herkunft) -> Wert<T> {
    Wert { wert, herkunft }
}

fn eine(toml: &str, name: &str) -> Einbindung {
    let mut alle = lade(toml, ALLE).unwrap();
    alle.remove(name).unwrap()
}

#[test]
fn ohne_einstellung_gelten_die_eingebauten_werte() {
    use Herkunft::Eingebaut as E;
    let x = eine(MINIMAL, "x");
    assert_eq!(x.sitekey, "sk_x");
    assert_eq!(x.secret_datei.to_str(), Some("/run/secrets/x"));
    assert_eq!(x.mindestalter_an, wert(true, E));
    assert_eq!(x.mindestalter_ms, wert(1500, E));
    assert_eq!(x.pow_bits, wert(16, E));
    assert_eq!(x.rate_an, wert(true, E));
    assert_eq!(x.fenster_s, wert(300, E));
    assert_eq!(x.erschweren_ab, wert(40, E));
    assert_eq!(x.ablehnen_ab, wert(128, E));
    for signal in [x.automation, x.tor, x.spamhaus_drop, x.rechenzentren] {
        assert_eq!(signal.modus, wert(Modus::Zaehlen, E));
        assert_eq!(signal.zuschlag_bits, wert(2, E));
    }
    assert_eq!(x.ausnahme_ips, wert(vec![], E));
    assert!(!x.abweichend());
}

#[test]
fn beispiel_erbt_und_ueberschreibt_je_feld() {
    use Herkunft::{Dienst, Einbindung as Eigen};
    let kontakt = eine(BEISPIEL, "kontakt");
    assert_eq!(kontakt.pow_bits, wert(16, Dienst));
    assert_eq!(kontakt.erschweren_ab, wert(40, Dienst));
    assert_eq!(kontakt.tor.modus, wert(Modus::Erschweren, Eigen));
    assert_eq!(kontakt.spamhaus_drop.modus, wert(Modus::Zaehlen, Dienst));
    assert_eq!(kontakt.rechenzentren.modus, wert(Modus::Zaehlen, Dienst));

    let partner = eine(BEISPIEL, "partner");
    assert_eq!(partner.tor.modus, wert(Modus::Aus, Eigen));
    assert_eq!(partner.erschweren_ab, wert(120, Eigen));
    assert_eq!(partner.ablehnen_ab, wert(400, Eigen));
    assert_eq!(partner.fenster_s, wert(300, Dienst));
    assert_eq!(partner.rate_an, wert(true, Dienst));
    let netz = Netz {
        adresse: IpAddr::from([192, 0, 2, 0]),
        praefix: 24,
    };
    assert_eq!(partner.ausnahme_ips, wert(vec![netz], Eigen));
}

#[test]
fn listen_werden_ersetzt_nicht_zusammengelegt() {
    let toml = format!(
        "[standard]\nhosts = [\"a.example.org\"]\nausnahme_ips = [\"192.0.2.1\", \"2001:db8::/32\"]\n\
         {MINIMAL}ausnahme_ips = []\n"
    );
    let x = eine(&toml, "x");
    assert_eq!(x.hosts.wert, ["x.example.org"]);
    assert_eq!(x.ausnahme_ips, wert(vec![], Herkunft::Einbindung));
}

#[test]
fn signal_als_tabelle_erbt_je_feld() {
    let toml = format!(
        "[standard]\nip_listen = {{ tor = \"erschweren\" }}\n{MINIMAL}\
         ip_listen = {{ tor = {{ zuschlag_bits = 4 }} }}\n\
         automation = {{ modus = \"aus\" }}\n\
         mindestalter = {{ sekunden = 2 }}\n"
    );
    let x = eine(&toml, "x");
    assert_eq!(x.tor.modus, wert(Modus::Erschweren, Herkunft::Dienst));
    assert_eq!(x.tor.zuschlag_bits, wert(4, Herkunft::Einbindung));
    assert_eq!(x.automation.modus.wert, Modus::Aus);
    assert_eq!(x.mindestalter_ms, wert(2000, Herkunft::Einbindung));
}

#[test]
fn abweichung_nach_unten_wird_sichtbar() {
    for zusatz in [
        "mindestalter = { modus = \"aus\" }",
        "rate = { modus = \"aus\" }",
    ] {
        assert!(
            eine(&format!("{MINIMAL}{zusatz}"), "x").abweichend(),
            "{zusatz}"
        );
    }
}

fn scheitert(toml: &str, erwartet: &str) {
    let fehler = lade(toml, ALLE).expect_err(toml).to_string();
    assert!(
        fehler.contains(erwartet),
        "{toml:?}: {fehler:?} ohne {erwartet:?}"
    );
}

#[test]
fn unbekannte_schluessel_scheitern() {
    scheitert("[standrd]\n", "standrd");
    for (zusatz, erwartet) in [
        ("sitkey = 1", "sitkey"),
        ("pow = { bit = 16 }", "bit"),
        ("rate = { fenster = 1 }", "fenster"),
        ("ip_listen = { tro = \"aus\" }", "tro"),
        ("ip_listen = { tor = { zuschlag = 1 } }", "zuschlag"),
        ("ip_listen = { tor = \"sperren\" }", "sperren"),
    ] {
        scheitert(&format!("{MINIMAL}{zusatz}"), erwartet);
    }
}

#[test]
fn werte_ausserhalb_des_bereichs_scheitern() {
    for (zusatz, erwartet) in [
        ("mindestalter = { sekunden = 0.4 }", "mindestalter.sekunden"),
        ("mindestalter = { sekunden = 5.1 }", "mindestalter.sekunden"),
        ("mindestalter = { sekunden = nan }", "mindestalter.sekunden"),
        ("pow = { bits = 9 }", "pow.bits"),
        ("pow = { bits = 23 }", "pow.bits"),
        ("rate = { fenster_s = 3601 }", "rate.fenster_s"),
        ("rate = { erschweren_ab = 0 }", "rate.erschweren_ab"),
        ("rate = { erschweren_ab = 129 }", "rate.ablehnen_ab"),
        (
            "automation = { zuschlag_bits = 7 }",
            "automation.zuschlag_bits",
        ),
        (
            "ip_listen = { tor = { zuschlag_bits = 0 } }",
            "ip_listen.tor.zuschlag_bits",
        ),
        ("ausnahme_ips = [\"192.0.2.0/33\"]", "ausnahme_ips"),
        ("ausnahme_ips = [\"0.0.0.0/0\"]", "ausnahme_ips"),
        ("ausnahme_ips = [\"büro\"]", "ausnahme_ips"),
    ] {
        scheitert(&format!("{MINIMAL}{zusatz}"), erwartet);
    }
    // auch in [standard], selbst wenn jede Einbindung es überschreibt
    scheitert(
        &format!("[standard]\npow = {{ bits = 30 }}\n{MINIMAL}pow = {{ bits = 16 }}"),
        "pow.bits",
    );
}

#[test]
fn pflichtfelder_und_doppelte_sitekeys() {
    scheitert(
        "[einbindung.x]\nsecret_datei = \"/s\"\nhosts = [\"h\"]",
        "sitekey",
    );
    scheitert(
        "[einbindung.x]\nsitekey = \"k\"\nhosts = [\"h\"]",
        "secret_datei",
    );
    scheitert(
        "[einbindung.x]\nsitekey = \"k\"\nsecret_datei = \"/s\"",
        "hosts",
    );
    scheitert("[standard]\nsitekey = \"k\"", "sitekey");
    scheitert("[standard]\nsecret_datei = \"/s\"", "secret_datei");
    let zweite = MINIMAL.replace("einbindung.x", "einbindung.y");
    scheitert(&format!("{MINIMAL}{zweite}"), "sk_x");
}

#[test]
fn abgeschaltete_liste_kann_keine_einbindung_einschalten() {
    let ohne_tor = &[IpListe::SpamhausDrop, IpListe::Rechenzentren];
    let fehler = lade(BEISPIEL, ohne_tor).unwrap_err().to_string();
    assert!(
        fehler.contains("kontakt") && fehler.contains("ip_listen.tor"),
        "{fehler}"
    );

    // geerbt (auch aus [standard]) heißt dann schlicht aus
    let toml = format!("[standard]\nip_listen = {{ tor = \"zaehlen\" }}\n{MINIMAL}");
    let x = lade(&toml, ohne_tor).unwrap().remove("x").unwrap();
    assert_eq!(x.tor.modus, wert(Modus::Aus, Herkunft::Dienst));
    // und ausdrücklich "aus" bleibt erlaubt
    lade(
        &format!("{MINIMAL}ip_listen = {{ tor = \"aus\" }}"),
        ohne_tor,
    )
    .unwrap();
}
