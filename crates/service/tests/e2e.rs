//! The whole way through the real program: HTTP, signals, restart, `check` and `show`.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};

const DEADLINE: Duration = Duration::from_secs(20);

const LISTS_OFF: [(&str, &str); 3] = [
    ("TORWACHE_LIST_TOR", "off"),
    ("TORWACHE_LIST_SPAMHAUS_DROP", "off"),
    ("TORWACHE_LIST_DATACENTER", "off"),
];

struct Program {
    child: Child,
    api: SocketAddr,
    counters: SocketAddr,
    log: Receiver<String>,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Program {
    fn start(e: &Env, proxies: &str) -> Self {
        Self::start_with(e, proxies, &[])
    }

    /// The IP lists are off unless `env` names a source: tests never reach the internet.
    fn start_with(e: &Env, proxies: &str, env: &[(&str, &str)]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_torwache"))
            .env("TORWACHE_ADDRESS", "127.0.0.1:0")
            .env("TORWACHE_COUNTERS_ADDRESS", "127.0.0.1:0")
            .env("TORWACHE_CONFIG", e.path("torwache.toml"))
            .env("TORWACHE_KEY_FILE", e.path("key"))
            .env("TORWACHE_USED_FILE", e.path("used"))
            .env("TORWACHE_PROXIES", proxies)
            .envs(LISTS_OFF)
            .env("TORWACHE_LIST_DIR", e.path("lists"))
            .envs(env.iter().copied())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (sender, log) = channel();
        let stderr = BufReader::new(child.stderr.take().unwrap());
        std::thread::spawn(move || {
            for line in stderr.lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });
        let unset = SocketAddr::from(([127, 0, 0, 1], 0));
        let mut p = Self {
            child,
            api: unset,
            counters: unset,
            log,
        };
        let line = p.wait_for("listening on ");
        let (_, rest) = line.split_once("listening on ").unwrap();
        let (api, counters) = rest.split_once(", counters on ").unwrap();
        p.api = api.parse().unwrap();
        p.counters = counters.parse().unwrap();
        p
    }

    fn wait_for(&mut self, part: &str) -> String {
        let end = Instant::now() + DEADLINE;
        let mut seen = String::new();
        while let Ok(line) = self.log.recv_timeout(end - Instant::now()) {
            if line.contains(part) {
                return line;
            }
            seen.push_str(&line);
            seen.push('\n');
        }
        panic!("\"{part}\" did not appear. Log:\n{seen}");
    }

    fn signal(&self, name: &str) {
        let status = Command::new("kill")
            .args([name, &self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn challenge(&self, from: Option<&str>) -> Reply {
        let mut headers = vec![("Origin", ORIGIN_CONTACT)];
        if let Some(from) = from {
            headers.push(("X-Forwarded-For", from));
        }
        let body = json!({"sitekey": "sk_contact_0001", "action": "contact"});
        send(
            self.api,
            "POST",
            "/v1/challenge",
            &headers,
            &body.to_string(),
        )
    }

    /// Like the widget: fetch a challenge, compute, wait for the minimum age, fetch the token.
    fn token(&self) -> String {
        let a = self.challenge(None);
        assert_eq!(a.status, 200, "{}", a.text);
        let challenge = a.json()["challenge"].as_str().unwrap().to_string();
        let nonce = compute(&challenge, a.json()["bits"].as_u64().unwrap() as u8);
        std::thread::sleep(Duration::from_millis(550));
        let body = json!({"challenge": challenge, "nonce": nonce}).to_string();
        let a = send(
            self.api,
            "POST",
            "/v1/solve",
            &[("Origin", ORIGIN_CONTACT)],
            &body,
        );
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()["token"].as_str().unwrap().to_string()
    }

    /// Like the operator's server.
    fn verify(&self, token: &str) -> Reply {
        let body = json!({"secret": SECRET_CONTACT, "token": token, "action": "contact"});
        send(self.api, "POST", "/v1/verify", &[], &body.to_string())
    }
}

struct Reply {
    status: u16,
    headers: String,
    text: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("not JSON: {}", self.text))
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.lines().find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| v.trim())
        })
    }
}

fn send(to: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Reply {
    let mut s = TcpStream::connect(to).unwrap();
    s.set_read_timeout(Some(DEADLINE)).unwrap();
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\nHost: {to}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(body);
    s.write_all(text.as_bytes()).unwrap();
    let mut raw = String::new();
    s.read_to_string(&mut raw).unwrap();
    let (head, text) = raw.split_once("\r\n\r\n").unwrap();
    Reply {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        headers: head.to_string(),
        text: text.to_string(),
    }
}

fn config() -> String {
    CONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nmin_age = { seconds = 0.5 }",
    )
}

#[test]
fn solve_verify_restart_and_never_twice() {
    let e = Env::new(&config());
    e.write("used", "torwache-used 1 0\n");
    let mut p = Program::start(&e, "");
    let token = p.token();
    // update with `stop-first`: SIGTERM stops cleanly
    p.signal("-TERM");
    assert!(p.child.wait().unwrap().success());
    assert!(TcpStream::connect(p.api).is_err());

    let p = Program::start(&e, "");
    let a = p.verify(&token);
    assert_eq!(a.status, 200);
    let j = a.json();
    assert_eq!(j["success"], true);
    assert_eq!(j["hostname"], "www.example.org");
    assert_eq!(j["action"], "contact");
    assert!(j["issued_at"].as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(
        p.verify(&token).json(),
        json!({"success": false, "reason": "used"})
    );
    drop(p);
    let p = Program::start(&e, "");
    assert_eq!(p.verify(&token).json()["reason"], "used");
}

#[test]
fn without_a_file_before_start_and_unwritable_503() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    let token = p.token();
    drop(p);
    std::fs::remove_file(e.path("used")).unwrap();
    let p = Program::start(&e, "");
    assert_eq!(p.verify(&token).json()["reason"], "before_start");
    assert_eq!(p.verify(&p.token()).json()["success"], true);
    // replace the file with a folder: no longer writable
    std::fs::remove_file(e.path("used")).unwrap();
    std::fs::create_dir(e.path("used")).unwrap();
    let a = p.verify(&p.token());
    assert_eq!(a.status, 503);
    assert_eq!(a.json()["reason"], "unavailable");
}

#[test]
fn errors_cors_healthz_and_counters() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    let post = |path: &str, origin: &str, body: &str| {
        send(p.api, "POST", path, &[("Origin", origin)], body)
    };

    let a = p.challenge(None);
    assert_eq!(
        a.header("access-control-allow-origin"),
        Some(ORIGIN_CONTACT)
    );
    assert_eq!(a.header("cache-control"), Some("no-store"));
    let preflight = send(
        p.api,
        "OPTIONS",
        "/v1/challenge",
        &[("Origin", ORIGIN_PARTNER)],
        "",
    );
    assert_eq!(preflight.status, 204);
    assert_eq!(
        preflight.header("access-control-allow-origin"),
        Some(ORIGIN_PARTNER)
    );
    assert_eq!(
        preflight.header("access-control-allow-headers"),
        Some("content-type")
    );
    let foreign = send(
        p.api,
        "OPTIONS",
        "/v1/solve",
        &[("Origin", "https://example.com")],
        "",
    );
    assert_eq!(foreign.header("access-control-allow-origin"), None);

    let good = json!({"sitekey": "sk_contact_0001", "action": "contact"}).to_string();
    let a = post("/v1/challenge", "https://example.com", &good);
    assert_eq!((a.status, a.json()), (403, json!({"reason": "bad_origin"})));
    let a = post(
        "/v1/challenge",
        ORIGIN_CONTACT,
        r#"{"sitekey":"x","action":"a"}"#,
    );
    assert_eq!(
        (a.status, a.json()),
        (400, json!({"reason": "bad_sitekey"}))
    );
    for path in ["/v1/challenge", "/v1/solve", "/v1/verify"] {
        let a = post(path, ORIGIN_CONTACT, "not json");
        assert_eq!(a.status, 400, "{path}");
        assert_eq!(a.json()["reason"], "bad_request", "{path}");
    }
    assert_eq!(
        post("/v1/verify", ORIGIN_CONTACT, &"x".repeat(20_000)).status,
        413
    );
    let a = post(
        "/v1/solve",
        ORIGIN_CONTACT,
        r#"{"challenge":"a.b","nonce":1}"#,
    );
    assert_eq!(
        (a.status, a.json()),
        (400, json!({"reason": "bad_signature"}))
    );
    // verifying is only for servers, not for browsers
    let a = p.verify("a.b");
    assert_eq!(a.header("access-control-allow-origin"), None);
    assert_eq!(
        a.json(),
        json!({"success": false, "reason": "bad_signature"})
    );

    let a = send(p.api, "GET", "/healthz", &[], "");
    assert_eq!(a.status, 200);
    assert_eq!(a.json(), json!({"contact": "ok", "partner": "ok"}));
    // counters only on their own address
    assert_eq!(send(p.api, "GET", "/counters", &[], "").status, 404);
    let a = send(p.counters, "GET", "/counters", &[], "");
    assert_eq!(a.json()["contact"]["challenge"], 1);
    assert!(!a.text.contains("127.0.0.1"));
}

#[test]
fn rate_per_visitor_ip_only_from_configured_proxies() {
    let e = Env::new(&config().replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nrate = { raise_at = 2, reject_at = 3 }",
    ));
    let p = Program::start(&e, "127.0.0.1, 10.0.0.0/8");
    let from = |chain: &str| p.challenge(Some(chain));
    assert_eq!(from("203.0.113.9").status, 200);
    // the visitor cannot fake anything on the left, the proxy on the right is skipped
    assert_eq!(from("192.0.2.1, 203.0.113.9, 10.1.2.3").json()["bits"], 12);
    let a = from("203.0.113.9");
    assert_eq!(
        (a.status, a.json()),
        (429, json!({"reason": "rate_limited"}))
    );
    let wait: u64 = a.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=300).contains(&wait));
    assert_eq!(
        a.header("access-control-allow-origin"),
        Some(ORIGIN_CONTACT)
    );
    assert_eq!(from("203.0.113.10").status, 200);
    drop(p);

    // without a configured proxy only the connection counts
    let p = Program::start(&e, "");
    let from = |chain: &str| p.challenge(Some(chain)).status;
    assert_eq!(
        [
            from("203.0.113.1"),
            from("203.0.113.2"),
            from("203.0.113.3")
        ],
        [200, 200, 429]
    );
}

#[test]
fn reload_via_sighup_without_restart_with_fallback() {
    let e = Env::new(&config());
    e.write("used", "torwache-used 1 0\n");
    let mut p = Program::start(&e, "");
    let pending = p.token();
    let bits = |p: &Program| p.challenge(None).json()["bits"].as_u64().unwrap();

    e.write_config(&config().replace("bits = 10", "bits = 11"));
    p.signal("-HUP");
    p.wait_for("settings reloaded");
    assert_eq!(bits(&p), 11);

    e.write_config("[defaults]\npow = { bits = 99 }\n");
    p.signal("-HUP");
    let line = p.wait_for("reload failed");
    assert!(line.contains("pow.bits"), "{line}");
    assert_eq!(bits(&p), 11);
    assert_eq!(p.verify(&pending).json()["success"], true);

    e.write_config(&config().replace(
        "automation = { mode = \"raise\" }",
        "rate = { mode = \"off\" }",
    ));
    p.signal("-HUP");
    let warning = p.wait_for("warning: [integration.contact]");
    assert!(
        warning.ends_with("switched off: rate") && !warning.contains("minimum age"),
        "{warning}"
    );
    let a = send(p.api, "GET", "/healthz", &[], "");
    assert_eq!(a.json()["contact"], "weakened");
}

fn run_command(e: &Env, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_torwache"))
        .args(args)
        .env("TORWACHE_CONFIG", e.path("torwache.toml"))
        .envs(LISTS_OFF)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn show_names_value_and_origin() {
    let e = Env::new(&config());
    let (ok, out, error) = run_command(&e, &["show", "contact"]);
    assert!(ok, "{error}");
    let lines: Vec<Vec<&str>> = out
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    let has = |expected: &str| {
        let expected: Vec<&str> = expected.split_whitespace().collect();
        assert!(lines.contains(&expected), "{expected:?} missing in:\n{out}");
    };
    has("integration contact value from");
    has("hosts www.example.org integration");
    has("min_age.mode on built-in");
    has("min_age.seconds 0.5 s defaults");
    has("pow 10 bits defaults");
    has("rate on, 40 / 128 per 300 s built-in");
    has("automation raise (+2) integration");
    has("ip_lists.tor off (not loaded) defaults");
    has("exempt_ips none built-in");

    let (ok, out, _) = run_command(&e, &["show", "partner"]);
    assert!(ok);
    assert!(out.contains("192.0.2.0/24"), "{out}");
    assert!(out.contains("rate.raise_at"), "{out}");

    let (ok, _, error) = run_command(&e, &["show", "nosuchname"]);
    assert!(!ok);
    assert!(error.contains("contact, partner"), "{error}");
}

#[test]
fn check_only_checks() {
    let e = Env::new(&config());
    let file = e.path("torwache.toml");
    let file = file.to_str().unwrap();
    let (ok, out, error) = run_command(&e, &["check", file]);
    assert!(ok, "{error}");
    assert!(out.contains("is valid"), "{out}");
    assert!(!e.path("used").exists());

    e.write_config(
        &config()
            .replace("www.example.org", "")
            .replace("[\"\"]", "[]"),
    );
    let (ok, _, error) = run_command(&e, &["check", file]);
    assert!(!ok);
    assert!(error.contains("hosts is missing"), "{error}");

    e.write_config(&config().replace("/contact_secret", "/missing"));
    let (ok, _, error) = run_command(&e, &["check", file]);
    assert!(!ok);
    assert!(
        error.contains("contact") && error.contains("missing"),
        "{error}"
    );

    assert!(
        error.contains("is not readable: it does not exist"),
        "{error}"
    );

    let (ok, _, error) = run_command(&e, &["unknown"]);
    assert!(!ok);
    assert!(error.contains("torwache show"), "{error}");
}

#[test]
fn automation_flag_and_exemption_list_over_http() {
    let e = Env::new(&config().replace(
        "automation = { mode = \"raise\" }",
        "automation = { mode = \"raise\" }\nexempt_ips = [\"192.0.2.0/24\"]",
    ));
    let p = Program::start(&e, "127.0.0.1");
    let bits = |from: &str, automation: bool| {
        let body =
            json!({"sitekey": "sk_contact_0001", "action": "contact", "automation": automation});
        let headers = [("Origin", ORIGIN_CONTACT), ("X-Forwarded-For", from)];
        send(p.api, "POST", "/v1/challenge", &headers, &body.to_string()).json()["bits"].clone()
    };
    assert_eq!(bits("203.0.113.1", false), 10);
    assert_eq!(bits("203.0.113.1", true), 12);
    assert_eq!(bits("192.0.2.9", true), 10);
}

/// Without normalising blanks: every origin starts under the heading.
#[test]
fn show_keeps_the_columns_with_long_values() {
    let e = Env::new(&config().replace(
        "hosts = [\"www.example.org\"]",
        "hosts = [\"www.example.org\", \"forms.example.org\"]\n\
         ip_lists = { tor = \"off\" }\n\
         exempt_ips = [\"192.0.2.0/24\", \"198.51.100.0/24\", \"2001:db8::/32\"]",
    ));
    for name in ["contact", "partner"] {
        let (ok, out, error) = run_command(&e, &["show", name]);
        assert!(ok, "{error}");
        let mut lines = out.lines();
        let column = lines.next().unwrap().find("from").unwrap();
        for line in lines {
            let before = line.get(..column).unwrap_or_default();
            let from = line.get(column..).unwrap_or_default();
            assert!(
                before.ends_with(' ') && ["built-in", "defaults", "integration"].contains(&from),
                "out of line: \"{line}\" in\n{out}"
            );
        }
    }
}

#[test]
fn start_errors_are_english() {
    let e = Env::new(&config());
    let start = |address: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_torwache"))
            .env("TORWACHE_ADDRESS", address)
            .env("TORWACHE_COUNTERS_ADDRESS", "127.0.0.1:0")
            .env("TORWACHE_CONFIG", e.path("torwache.toml"))
            .env("TORWACHE_KEY_FILE", e.path("key"))
            .env("TORWACHE_USED_FILE", e.path("used"))
            .envs(LISTS_OFF)
            .env("TORWACHE_LIST_DIR", e.path("lists"))
            .output()
            .unwrap();
        assert!(!out.status.success());
        String::from_utf8(out.stderr).unwrap()
    };
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let f = start(&taken.local_addr().unwrap().to_string());
    assert!(f.contains("the address is already in use"), "{f}");
    let f = start("somewhere");
    assert!(f.contains("not a valid address"), "{f}");
    std::fs::remove_file(e.path("key")).unwrap();
    let f = start("127.0.0.1:0");
    assert!(f.contains("is not readable: it does not exist"), "{f}");
}

/// Serves fixed files over HTTP on loopback; an unknown path answers 404.
fn list_server(files: Vec<(&'static str, String)>) -> SocketAddr {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in server.incoming().map_while(Result::ok) {
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().and_then(Result::ok).unwrap_or_default();
            for line in lines.map_while(Result::ok) {
                if line.is_empty() {
                    break;
                }
            }
            let path = request.split(' ').nth(1).unwrap_or_default();
            let (status, body) = match files.iter().find(|(p, _)| *p == path) {
                Some((_, body)) => ("200 OK", body.as_str()),
                None => ("404 Not Found", ""),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    address
}

#[test]
fn ip_lists_are_loaded_counted_and_raise_only_where_set() {
    let e = Env::new(&config().replace(
        "automation = { mode = \"raise\" }",
        "ip_lists = { tor = \"raise\" }\nexempt_ips = [\"9.9.9.0/24\"]",
    ));
    e.write("used", "torwache-used 1 0\n");
    let server = list_server(vec![("/tor", list_of(300, &["8.8.8.8", "9.9.9.9"]))]);
    let tor = format!("http://{server}/tor");
    let missing = format!("http://{server}/missing");
    let env = [
        ("TORWACHE_LIST_TOR", tor.as_str()),
        ("TORWACHE_LIST_DATACENTER", missing.as_str()),
    ];
    let mut p = Program::start_with(&e, "127.0.0.1", &env);
    p.wait_for("IP list tor: 302 entries");
    p.wait_for("IP list datacenter: not loaded yet");

    let ask = |p: &Program, sitekey: &str, origin: &str, from: &str| {
        let body = json!({"sitekey": sitekey, "action": "contact"}).to_string();
        let headers = [("Origin", origin), ("X-Forwarded-For", from)];
        send(p.api, "POST", "/v1/challenge", &headers, &body)
    };
    let contact = ask(&p, "sk_contact_0001", ORIGIN_CONTACT, "8.8.8.8");
    assert_eq!(
        (contact.status, contact.json()["bits"].clone()),
        (200, json!(12))
    );
    let partner = ask(&p, "sk_partner_0002", ORIGIN_PARTNER, "8.8.8.8");
    assert_eq!(partner.json()["bits"], 10);
    let exempt = ask(&p, "sk_contact_0001", ORIGIN_CONTACT, "9.9.9.9");
    assert_eq!(exempt.json()["bits"], 10);

    let challenge = contact.json()["challenge"].as_str().unwrap().to_string();
    let nonce = compute(&challenge, 12);
    std::thread::sleep(Duration::from_millis(550));
    let body = json!({"challenge": challenge, "nonce": nonce}).to_string();
    let headers = [("Origin", ORIGIN_CONTACT), ("X-Forwarded-For", "8.8.8.8")];
    let solved = send(p.api, "POST", "/v1/solve", &headers, &body);
    assert_eq!(solved.status, 200, "{}", solved.text);
    let token = solved.json()["token"].as_str().unwrap().to_string();
    assert_eq!(p.verify(&token).json()["success"], true);

    let counters = send(p.counters, "GET", "/counters", &[], "");
    let j = counters.json();
    assert_eq!(j["contact"]["tor_hit"], 1);
    assert_eq!(j["contact"]["tor_raised"], 1);
    assert_eq!(j["contact"]["tor_solve_hit"], 1);
    assert_eq!(j["partner"]["tor_hit"], 1);
    assert_eq!(j["partner"].get("tor_raised"), None);
    assert!(!counters.text.contains("8.8.8.8"), "{}", counters.text);

    let health = send(p.api, "GET", "/healthz", &[], "").json();
    assert_eq!(health["contact"], "ok");
    assert_eq!(
        health["ip_lists"]["tor"],
        json!({"state": "ok", "age_hours": 0, "entries": 302})
    );
    assert_eq!(
        health["ip_lists"]["datacenter"],
        json!({"state": "missing", "age_hours": null, "entries": 0})
    );
    drop(p);

    // after a restart the stored list counts again, even though the source is gone
    let gone = [("TORWACHE_LIST_TOR", missing.as_str())];
    let p = Program::start_with(&e, "127.0.0.1", &gone);
    let again = ask(&p, "sk_contact_0001", ORIGIN_CONTACT, "8.8.8.8");
    assert_eq!(again.json()["bits"], 12);
}

#[test]
fn list_sources_must_be_https() {
    let e = Env::new(&config());
    let file = e.path("torwache.toml");
    let out = Command::new(env!("CARGO_BIN_EXE_torwache"))
        .args(["check", file.to_str().unwrap()])
        .env("TORWACHE_LIST_TOR", "http://example.org/tor")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(
        error.contains("TORWACHE_LIST_TOR") && error.contains("https"),
        "{error}"
    );
}

#[test]
fn turnstile_uses_the_same_verification_and_consumption() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    let url = "/turnstile/v0/siteverify";
    let check = |secret: &str, token: &str| {
        let body = json!({"secret":secret, "response":token});
        send(p.api, "POST", url, &[], &body.to_string())
    };
    let token = p.token();
    assert_eq!(
        check(SECRET_PARTNER, &token).json()["error-codes"],
        json!(["invalid-input-secret"])
    );
    assert_eq!(
        check(SECRET_CONTACT, &token).json(),
        json!({
            "success":true,"error-codes":[],"hostname":"www.example.org","action":"contact"
        })
    );
    assert_eq!(p.verify(&token).json()["reason"], "used");
    let token = p.token();
    assert_eq!(p.verify(&token).json()["success"], true);
    assert_eq!(
        check(SECRET_CONTACT, &token).json(),
        json!({
            "success":false,"error-codes":["timeout-or-duplicate"]
        })
    );
    for (body, code) in [
        ("{}", "missing-input-secret"),
        (r#"{"secret":"value"}"#, "missing-input-response"),
        ("{", "bad-request"),
    ] {
        let r = send(p.api, "POST", url, &[], body);
        assert_eq!(r.json(), json!({"success": false, "error-codes":[code]}));
        assert_eq!(r.header("access-control-allow-origin"), None);
    }
}

#[test]
fn turnstile_script_is_served_for_both_render_modes() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    for path in [
        "/turnstile/v0/api.js",
        "/turnstile/v0/api.js?render=explicit",
    ] {
        let r = send(p.api, "GET", path, &[], "");
        assert_eq!(r.status, 200);
        assert!(r.header("content-type").unwrap().contains("javascript"));
        assert!(r.text.contains("cf-turnstile-response"));
    }
}
