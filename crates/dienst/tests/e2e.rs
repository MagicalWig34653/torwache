//! Ganzer Weg durch das echte Programm: HTTP, Signale, Neustart, `pruefe` und `zeige`.

mod gemeinsam;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use gemeinsam::*;
use serde_json::{Value, json};

const FRIST: Duration = Duration::from_secs(20);

struct Programm {
    kind: Child,
    api: SocketAddr,
    zaehler: SocketAddr,
    log: Receiver<String>,
}

impl Drop for Programm {
    fn drop(&mut self) {
        let _ = self.kind.kill();
        let _ = self.kind.wait();
    }
}

impl Programm {
    fn start(u: &Umgebung, proxys: &str) -> Self {
        let mut kind = Command::new(env!("CARGO_BIN_EXE_torwache"))
            .env("TORWACHE_ADRESSE", "127.0.0.1:0")
            .env("TORWACHE_ZAEHLER_ADRESSE", "127.0.0.1:0")
            .env("TORWACHE_KONFIG", u.pfad("torwache.toml"))
            .env("TORWACHE_SCHLUESSEL_DATEI", u.pfad("schluessel"))
            .env("TORWACHE_VERBRAUCH_DATEI", u.pfad("verbrauch"))
            .env("TORWACHE_PROXYS", proxys)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (sende, log) = channel();
        let stderr = BufReader::new(kind.stderr.take().unwrap());
        std::thread::spawn(move || {
            for zeile in stderr.lines().map_while(Result::ok) {
                let _ = sende.send(zeile);
            }
        });
        let frei = SocketAddr::from(([127, 0, 0, 1], 0));
        let mut p = Self {
            kind,
            api: frei,
            zaehler: frei,
            log,
        };
        let zeile = p.warte_auf("lauscht auf ");
        let (_, rest) = zeile.split_once("lauscht auf ").unwrap();
        let (api, zaehler) = rest.split_once(", Zähler auf ").unwrap();
        p.api = api.parse().unwrap();
        p.zaehler = zaehler.parse().unwrap();
        p
    }

    fn warte_auf(&mut self, teil: &str) -> String {
        let ende = Instant::now() + FRIST;
        let mut gesehen = String::new();
        while let Ok(zeile) = self.log.recv_timeout(ende - Instant::now()) {
            if zeile.contains(teil) {
                return zeile;
            }
            gesehen.push_str(&zeile);
            gesehen.push('\n');
        }
        panic!("„{teil}“ kam nicht. Log:\n{gesehen}");
    }

    fn signal(&self, name: &str) {
        let status = Command::new("kill")
            .args([name, &self.kind.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn challenge(&self, von: Option<&str>) -> Antwort {
        let mut kopf = vec![("Origin", ORIGIN_KONTAKT)];
        if let Some(von) = von {
            kopf.push(("X-Forwarded-For", von));
        }
        let koerper = json!({"sitekey": "sk_kontakt_0001", "action": "kontakt"});
        anfrage(
            self.api,
            "POST",
            "/v1/challenge",
            &kopf,
            &koerper.to_string(),
        )
    }

    /// Wie das Widget: Aufgabe holen, rechnen, Mindestalter abwarten, Token holen.
    fn token(&self) -> String {
        let a = self.challenge(None);
        assert_eq!(a.status, 200, "{}", a.text);
        let challenge = a.json()["challenge"].as_str().unwrap().to_string();
        let nonce = rechne(&challenge, a.json()["bits"].as_u64().unwrap() as u8);
        std::thread::sleep(Duration::from_millis(550));
        let koerper = json!({"challenge": challenge, "nonce": nonce}).to_string();
        let a = anfrage(
            self.api,
            "POST",
            "/v1/solve",
            &[("Origin", ORIGIN_KONTAKT)],
            &koerper,
        );
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()["token"].as_str().unwrap().to_string()
    }

    /// Wie der Server des Betreibers.
    fn verify(&self, token: &str) -> Antwort {
        let koerper = json!({"secret": SECRET_KONTAKT, "token": token, "action": "kontakt"});
        anfrage(self.api, "POST", "/v1/verify", &[], &koerper.to_string())
    }
}

struct Antwort {
    status: u16,
    kopf: String,
    text: String,
}

impl Antwort {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("kein JSON: {}", self.text))
    }

    fn kopfzeile(&self, name: &str) -> Option<&str> {
        self.kopf.lines().find_map(|z| {
            let (n, w) = z.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| w.trim())
        })
    }
}

fn anfrage(
    an: SocketAddr,
    methode: &str,
    pfad: &str,
    kopf: &[(&str, &str)],
    koerper: &str,
) -> Antwort {
    let mut s = TcpStream::connect(an).unwrap();
    s.set_read_timeout(Some(FRIST)).unwrap();
    let mut text = format!(
        "{methode} {pfad} HTTP/1.1\r\nHost: {an}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        koerper.len()
    );
    for (name, wert) in kopf {
        text.push_str(&format!("{name}: {wert}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(koerper);
    s.write_all(text.as_bytes()).unwrap();
    let mut roh = String::new();
    s.read_to_string(&mut roh).unwrap();
    let (kopf, text) = roh.split_once("\r\n\r\n").unwrap();
    Antwort {
        status: kopf.split(' ').nth(1).unwrap().parse().unwrap(),
        kopf: kopf.to_string(),
        text: text.to_string(),
    }
}

fn konfig() -> String {
    KONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nmindestalter = { sekunden = 0.5 }",
    )
}

#[test]
fn loesen_pruefen_neustart_und_nie_zweimal() {
    let u = Umgebung::neu(&konfig());
    u.schreibe("verbrauch", "torwache-verbrauch 1 0\n");
    let mut p = Programm::start(&u, "");
    let token = p.token();
    // Update mit `stop-first`: SIGTERM beendet sauber
    p.signal("-TERM");
    assert!(p.kind.wait().unwrap().success());
    assert!(TcpStream::connect(p.api).is_err());

    let p = Programm::start(&u, "");
    let a = p.verify(&token);
    assert_eq!(a.status, 200);
    let j = a.json();
    assert_eq!(j["success"], true);
    assert_eq!(j["hostname"], "www.example.org");
    assert_eq!(j["action"], "kontakt");
    assert!(j["issued_at"].as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(
        p.verify(&token).json(),
        json!({"success": false, "reason": "used"})
    );
    drop(p);
    let p = Programm::start(&u, "");
    assert_eq!(p.verify(&token).json()["reason"], "used");
}

#[test]
fn ohne_datei_before_start_und_nicht_beschreibbar_503() {
    let u = Umgebung::neu(&konfig());
    let p = Programm::start(&u, "");
    let token = p.token();
    drop(p);
    std::fs::remove_file(u.pfad("verbrauch")).unwrap();
    let p = Programm::start(&u, "");
    assert_eq!(p.verify(&token).json()["reason"], "before_start");
    assert_eq!(p.verify(&p.token()).json()["success"], true);
    // die Datei durch einen Ordner ersetzen: nicht mehr beschreibbar
    std::fs::remove_file(u.pfad("verbrauch")).unwrap();
    std::fs::create_dir(u.pfad("verbrauch")).unwrap();
    let a = p.verify(&p.token());
    assert_eq!(a.status, 503);
    assert_eq!(a.json()["reason"], "unavailable");
}

#[test]
fn fehler_cors_healthz_und_zaehler() {
    let u = Umgebung::neu(&konfig());
    let p = Programm::start(&u, "");
    let post = |pfad: &str, origin: &str, koerper: &str| {
        anfrage(p.api, "POST", pfad, &[("Origin", origin)], koerper)
    };

    let a = p.challenge(None);
    assert_eq!(
        a.kopfzeile("access-control-allow-origin"),
        Some(ORIGIN_KONTAKT)
    );
    assert_eq!(a.kopfzeile("cache-control"), Some("no-store"));
    let vorab = anfrage(
        p.api,
        "OPTIONS",
        "/v1/challenge",
        &[("Origin", ORIGIN_PARTNER)],
        "",
    );
    assert_eq!(vorab.status, 204);
    assert_eq!(
        vorab.kopfzeile("access-control-allow-origin"),
        Some(ORIGIN_PARTNER)
    );
    assert_eq!(
        vorab.kopfzeile("access-control-allow-headers"),
        Some("content-type")
    );
    let fremd = anfrage(
        p.api,
        "OPTIONS",
        "/v1/solve",
        &[("Origin", "https://example.com")],
        "",
    );
    assert_eq!(fremd.kopfzeile("access-control-allow-origin"), None);

    let gut = json!({"sitekey": "sk_kontakt_0001", "action": "kontakt"}).to_string();
    let a = post("/v1/challenge", "https://example.com", &gut);
    assert_eq!((a.status, a.json()), (403, json!({"reason": "bad_origin"})));
    let a = post(
        "/v1/challenge",
        ORIGIN_KONTAKT,
        r#"{"sitekey":"x","action":"a"}"#,
    );
    assert_eq!(
        (a.status, a.json()),
        (400, json!({"reason": "bad_sitekey"}))
    );
    for pfad in ["/v1/challenge", "/v1/solve", "/v1/verify"] {
        let a = post(pfad, ORIGIN_KONTAKT, "kein json");
        assert_eq!(a.status, 400, "{pfad}");
        assert_eq!(a.json()["reason"], "bad_request", "{pfad}");
    }
    assert_eq!(
        post("/v1/verify", ORIGIN_KONTAKT, &"x".repeat(20_000)).status,
        413
    );
    let a = post(
        "/v1/solve",
        ORIGIN_KONTAKT,
        r#"{"challenge":"a.b","nonce":1}"#,
    );
    assert_eq!(
        (a.status, a.json()),
        (400, json!({"reason": "bad_signature"}))
    );
    // Prüfen ist nur für Server, nicht für Browser
    let a = p.verify("a.b");
    assert_eq!(a.kopfzeile("access-control-allow-origin"), None);
    assert_eq!(
        a.json(),
        json!({"success": false, "reason": "bad_signature"})
    );

    let a = anfrage(p.api, "GET", "/healthz", &[], "");
    assert_eq!(a.status, 200);
    assert_eq!(a.json(), json!({"kontakt": "ok", "partner": "ok"}));
    // Zähler nur auf der eigenen Adresse
    assert_eq!(anfrage(p.api, "GET", "/zaehler", &[], "").status, 404);
    let a = anfrage(p.zaehler, "GET", "/zaehler", &[], "");
    assert_eq!(a.json()["kontakt"]["challenge"], 1);
    assert!(!a.text.contains("127.0.0.1"));
}

#[test]
fn rate_je_besucher_ip_nur_von_eingetragenen_proxys() {
    let u = Umgebung::neu(&konfig().replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nrate = { erschweren_ab = 2, ablehnen_ab = 3 }",
    ));
    let p = Programm::start(&u, "127.0.0.1, 10.0.0.0/8");
    let von = |kette: &str| p.challenge(Some(kette));
    assert_eq!(von("203.0.113.9").status, 200);
    // der Besucher kann links nichts vorgeben, der rechte Proxy wird übersprungen
    assert_eq!(von("192.0.2.1, 203.0.113.9, 10.1.2.3").json()["bits"], 12);
    let a = von("203.0.113.9");
    assert_eq!(
        (a.status, a.json()),
        (429, json!({"reason": "rate_limited"}))
    );
    let warten: u64 = a.kopfzeile("retry-after").unwrap().parse().unwrap();
    assert!((1..=300).contains(&warten));
    assert_eq!(
        a.kopfzeile("access-control-allow-origin"),
        Some(ORIGIN_KONTAKT)
    );
    assert_eq!(von("203.0.113.10").status, 200);
    drop(p);

    // ohne eingetragenen Proxy zählt nur die Verbindung
    let p = Programm::start(&u, "");
    let von = |kette: &str| p.challenge(Some(kette)).status;
    assert_eq!(
        [von("203.0.113.1"), von("203.0.113.2"), von("203.0.113.3")],
        [200, 200, 429]
    );
}

#[test]
fn neuladen_per_sighup_ohne_neustart_mit_rueckfall() {
    let u = Umgebung::neu(&konfig());
    u.schreibe("verbrauch", "torwache-verbrauch 1 0\n");
    let mut p = Programm::start(&u, "");
    let offen = p.token();
    let bits = |p: &Programm| p.challenge(None).json()["bits"].as_u64().unwrap();

    u.schreibe_konfig(&konfig().replace("bits = 10", "bits = 11"));
    p.signal("-HUP");
    p.warte_auf("Einstellungen neu geladen");
    assert_eq!(bits(&p), 11);

    u.schreibe_konfig("[standard]\npow = { bits = 99 }\n");
    p.signal("-HUP");
    let zeile = p.warte_auf("Neuladen fehlgeschlagen");
    assert!(zeile.contains("pow.bits"), "{zeile}");
    assert_eq!(bits(&p), 11);
    assert_eq!(p.verify(&offen).json()["success"], true);

    u.schreibe_konfig(&konfig().replace(
        "automation = { modus = \"erschweren\" }",
        "rate = { modus = \"aus\" }",
    ));
    p.signal("-HUP");
    let warnung = p.warte_auf("Warnung: [einbindung.kontakt]");
    assert!(
        warnung.ends_with("Rate aus") && !warnung.contains("Mindestalter"),
        "{warnung}"
    );
    let a = anfrage(p.api, "GET", "/healthz", &[], "");
    assert_eq!(a.json()["kontakt"], "abweichend");
}

fn befehl(u: &Umgebung, args: &[&str]) -> (bool, String, String) {
    let aus = Command::new(env!("CARGO_BIN_EXE_torwache"))
        .args(args)
        .env("TORWACHE_KONFIG", u.pfad("torwache.toml"))
        .output()
        .unwrap();
    (
        aus.status.success(),
        String::from_utf8(aus.stdout).unwrap(),
        String::from_utf8(aus.stderr).unwrap(),
    )
}

#[test]
fn zeige_nennt_wert_und_herkunft() {
    let u = Umgebung::neu(&konfig());
    let (ok, aus, fehler) = befehl(&u, &["zeige", "kontakt"]);
    assert!(ok, "{fehler}");
    let zeilen: Vec<Vec<&str>> = aus
        .lines()
        .map(|z| z.split_whitespace().collect())
        .collect();
    let hat = |soll: &str| {
        let soll: Vec<&str> = soll.split_whitespace().collect();
        assert!(zeilen.contains(&soll), "{soll:?} fehlt in:\n{aus}");
    };
    hat("Einbindung kontakt Wert Herkunft");
    hat("hosts www.example.org Einbindung");
    hat("mindestalter.modus an Eingebaut");
    hat("mindestalter.sekunden 0,5 s Dienst");
    hat("pow 10 Bit Dienst");
    hat("rate an, 40 / 128 je 300 s Eingebaut");
    hat("automation erschweren (+2) Einbindung");
    hat("ip_listen.tor aus (nicht geladen) Dienst");
    hat("ausnahme_ips keine Eingebaut");

    let (ok, aus, _) = befehl(&u, &["zeige", "partner"]);
    assert!(ok);
    assert!(aus.contains("192.0.2.0/24"), "{aus}");
    assert!(aus.contains("rate.erschweren_ab"), "{aus}");

    let (ok, _, fehler) = befehl(&u, &["zeige", "gibtsnicht"]);
    assert!(!ok);
    assert!(fehler.contains("kontakt, partner"), "{fehler}");
}

#[test]
fn pruefe_prueft_nur() {
    let u = Umgebung::neu(&konfig());
    let datei = u.pfad("torwache.toml");
    let datei = datei.to_str().unwrap();
    let (ok, aus, fehler) = befehl(&u, &["pruefe", datei]);
    assert!(ok, "{fehler}");
    assert!(aus.contains("in Ordnung"), "{aus}");
    assert!(!u.pfad("verbrauch").exists());

    u.schreibe_konfig(
        &konfig()
            .replace("www.example.org", "")
            .replace("[\"\"]", "[]"),
    );
    let (ok, _, fehler) = befehl(&u, &["pruefe", datei]);
    assert!(!ok);
    assert!(fehler.contains("hosts fehlt"), "{fehler}");

    u.schreibe_konfig(&konfig().replace("/kontakt_secret", "/fehlt"));
    let (ok, _, fehler) = befehl(&u, &["pruefe", datei]);
    assert!(!ok);
    assert!(
        fehler.contains("kontakt") && fehler.contains("fehlt"),
        "{fehler}"
    );

    assert!(fehler.contains("nicht lesbar: gibt es nicht"), "{fehler}");

    let (ok, _, fehler) = befehl(&u, &["unbekannt"]);
    assert!(!ok);
    assert!(fehler.contains("torwache zeige"), "{fehler}");
}

#[test]
fn automationsmerker_und_ausnahmeliste_ueber_http() {
    let u = Umgebung::neu(&konfig().replace(
        "automation = { modus = \"erschweren\" }",
        "automation = { modus = \"erschweren\" }\nausnahme_ips = [\"192.0.2.0/24\"]",
    ));
    let p = Programm::start(&u, "127.0.0.1");
    let bits = |von: &str, automation: bool| {
        let koerper =
            json!({"sitekey": "sk_kontakt_0001", "action": "kontakt", "automation": automation});
        let kopf = [("Origin", ORIGIN_KONTAKT), ("X-Forwarded-For", von)];
        anfrage(p.api, "POST", "/v1/challenge", &kopf, &koerper.to_string()).json()["bits"].clone()
    };
    assert_eq!(bits("203.0.113.1", false), 10);
    assert_eq!(bits("203.0.113.1", true), 12);
    assert_eq!(bits("192.0.2.9", true), 10);
}

/// Ohne Leerzeichen zu normalisieren: jede Herkunft beginnt unter der Überschrift.
#[test]
fn zeige_haelt_die_spalten_auch_bei_langen_werten() {
    let u = Umgebung::neu(&konfig().replace(
        "hosts = [\"www.example.org\"]",
        "hosts = [\"www.example.org\", \"formulare.example.org\"]\n\
         ip_listen = { tor = \"aus\" }\n\
         ausnahme_ips = [\"192.0.2.0/24\", \"198.51.100.0/24\", \"2001:db8::/32\"]",
    ));
    for name in ["kontakt", "partner"] {
        let (ok, aus, fehler) = befehl(&u, &["zeige", name]);
        assert!(ok, "{fehler}");
        let mut zeilen = aus.lines();
        let spalte = zeilen.next().unwrap().find("Herkunft").unwrap();
        for zeile in zeilen {
            let davor = zeile.get(..spalte).unwrap_or_default();
            let herkunft = zeile.get(spalte..).unwrap_or_default();
            assert!(
                davor.ends_with(' ') && ["Eingebaut", "Dienst", "Einbindung"].contains(&herkunft),
                "verrutscht: „{zeile}“ in\n{aus}"
            );
        }
    }
}

#[test]
fn startfehler_sind_deutsch() {
    let u = Umgebung::neu(&konfig());
    let starte = |adresse: &str| {
        let aus = Command::new(env!("CARGO_BIN_EXE_torwache"))
            .env("TORWACHE_ADRESSE", adresse)
            .env("TORWACHE_ZAEHLER_ADRESSE", "127.0.0.1:0")
            .env("TORWACHE_KONFIG", u.pfad("torwache.toml"))
            .env("TORWACHE_SCHLUESSEL_DATEI", u.pfad("schluessel"))
            .env("TORWACHE_VERBRAUCH_DATEI", u.pfad("verbrauch"))
            .output()
            .unwrap();
        assert!(!aus.status.success());
        String::from_utf8(aus.stderr).unwrap()
    };
    let belegt = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let f = starte(&belegt.local_addr().unwrap().to_string());
    assert!(f.contains("die Adresse ist schon belegt"), "{f}");
    let f = starte("irgendwo");
    assert!(f.contains("keine gültige Adresse"), "{f}");
    std::fs::remove_file(u.pfad("schluessel")).unwrap();
    let f = starte("127.0.0.1:0");
    assert!(f.contains("nicht lesbar: gibt es nicht"), "{f}");
}
