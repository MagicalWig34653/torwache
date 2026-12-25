//! The whole way through the real program: HTTP, signals and restart.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::SocketAddr;
use std::time::Duration;

use common::program::*;
use common::*;
use serde_json::{Value, json};

fn config() -> String {
    CONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nmin_age = { seconds = 0.5 }",
    )
}

#[test]
fn solve_verify_restart_and_never_twice() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    let token = p.token();
    p.stop();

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
    // also after a kill: it was on disk before the answer
    let p = Program::start(&e, "");
    assert_eq!(p.verify(&token).json()["reason"], "used");
}

#[test]
fn without_a_database_before_start_and_unwritable_503() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    let token = p.token();
    p.stop();
    std::fs::remove_file(e.path("torwache.db")).unwrap();
    let p = Program::start(&e, "");
    assert_eq!(p.verify(&token).json()["reason"], "before_start");
    assert_eq!(p.verify(&p.token()).json()["success"], true);
    // somebody else holds the database: nothing can be written
    let token = p.token();
    let other = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let a = p.verify(&token);
    assert_eq!(a.status, 503);
    assert_eq!(a.json()["reason"], "unavailable");
    other.execute_batch("ROLLBACK").unwrap();
    assert_eq!(p.verify(&token).json()["success"], true);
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
    // numbers only on the management address
    assert_eq!(send(p.api, "GET", "/admin/v1/stats", &[], "").status, 404);
    assert_eq!(send(p.api, "POST", "/mcp", &[], "{}").status, 404);
    let totals = p.totals("contact");
    assert_eq!(totals["challenge"], 1);
    assert_eq!(totals["bad_origin"], 1);
}

#[test]
fn rate_per_visitor_ip_only_from_configured_proxies() {
    let e = Env::new(&config().replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nrate = { raise_at = 2, slow_at = 3 }",
    ));
    let p = Program::start(&e, "127.0.0.1, 10.0.0.0/8");
    let from = |chain: &str| p.challenge(Some(chain));
    assert_eq!(from("203.0.113.9").status, 200);
    // the visitor cannot fake anything on the left, the proxy on the right is skipped
    assert_eq!(from("192.0.2.1, 203.0.113.9, 10.1.2.3").json()["bits"], 12);
    let a = from("203.0.113.9");
    assert_eq!((a.status, a.json()["bits"].as_u64()), (200, Some(14)));
    assert_eq!(from("203.0.113.10").status, 200);
    drop(p);

    // without a configured proxy only the connection counts
    let p = Program::start(&e, "");
    let from = |chain: &str| p.challenge(Some(chain)).json()["bits"].as_u64().unwrap();
    assert_eq!(
        [
            from("203.0.113.1"),
            from("203.0.113.2"),
            from("203.0.113.3")
        ],
        [10, 12, 14]
    );
}

#[test]
fn a_special_character_in_x_forwarded_for_does_not_hide_the_visitor() {
    let e = Env::new(&config().replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nrate = { raise_at = 2, slow_at = 3 }",
    ));
    let p = Program::start(&e, "127.0.0.1");
    // what a proxy that appends passes on: the visitor's own bytes, then the real address
    let bits = |visitor: &str| {
        let chain = format!("\u{e9}, {visitor}");
        p.challenge(Some(&chain)).json()["bits"].as_u64().unwrap()
    };
    // three visitors, each with their own rate; counted as the proxy it would be 10, 12, 14
    assert_eq!(
        [
            bits("203.0.113.1"),
            bits("203.0.113.2"),
            bits("203.0.113.3")
        ],
        [10, 10, 10]
    );
}

#[test]
fn an_unlisted_proxy_is_warned_about_once_without_the_visitor_address() {
    let e = Env::new(&config());
    let warnings = |log: &[String]| {
        log.iter()
            .filter(|l| l.contains("X-Forwarded-For"))
            .cloned()
            .collect::<Vec<_>>()
    };

    // behind a proxy that is not in TORWACHE_PROXIES: one warning, however many requests
    let mut p = Program::start(&e, "");
    for visitor in ["203.0.113.9", "203.0.113.10", "203.0.113.11"] {
        assert_eq!(p.challenge(Some(visitor)).status, 200);
    }
    // a request without the header says nothing
    assert_eq!(p.challenge(None).status, 200);
    let log = p.finish();
    let found = warnings(&log);
    assert_eq!(found.len(), 1, "{log:?}");
    assert!(found[0].contains("127.0.0.1"), "{found:?}");
    assert!(found[0].contains("TORWACHE_PROXIES"), "{found:?}");
    assert!(!log.join("\n").contains("203.0.113."), "{log:?}");

    // listed: nothing to warn about
    let mut p = Program::start(&e, "127.0.0.1");
    assert_eq!(p.challenge(Some("203.0.113.9")).status, 200);
    let log = p.finish();
    assert!(warnings(&log).is_empty(), "{log:?}");
}

#[test]
fn a_change_applies_without_restart_and_the_log_says_what_protects_less() {
    let e = Env::new(&config());
    let mut p = Program::start(&e, "");
    let pending = p.token();
    let a = p.admin(
        "PATCH",
        "/admin/v1/integrations/contact",
        json!({"rate": {"mode": "off"}}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let warning = p.wait_for("warning: [integration.contact]");
    assert!(
        warning.ends_with("switched off: rate") && !warning.contains("minimum age"),
        "{warning}"
    );
    let a = send(p.api, "GET", "/healthz", &[], "");
    assert_eq!(a.json()["contact"], "weakened");
    assert_eq!(p.verify(&pending).json()["success"], true);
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

#[test]
fn start_errors_are_english() {
    let e = Env::new(&config());
    let start = |address: &str| {
        let out = command(&e)
            .env("TORWACHE_ADDRESS", address)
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

    let out = command(&e).arg("unknown").output().unwrap();
    assert!(!out.status.success());
    let help = String::from_utf8(out.stderr).unwrap();
    assert!(help.contains("start the service"), "{help}");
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

    let contact_totals = p.totals("contact");
    assert_eq!(contact_totals["tor_hit"], 1);
    assert_eq!(contact_totals["tor_raised"], 1);
    assert_eq!(contact_totals["tor_solve_hit"], 1);
    let partner_totals = p.totals("partner");
    assert_eq!(partner_totals["tor_hit"], 1);
    assert_eq!(partner_totals["tor_raised"], Value::Null);
    let all = p.admin("GET", "/admin/v1/stats", Value::Null);
    assert!(!all.text.contains("8.8.8.8"), "{}", all.text);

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
    let out = command(&e)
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

#[test]
fn the_widget_script_is_cacheable_and_everything_else_is_not() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    let get = |path: &str, headers: &[(&str, &str)]| send(p.api, "GET", path, headers, "");
    let path = "/turnstile/v0/api.js";

    let first = get(path, &[]);
    assert_eq!(first.status, 200);
    assert_eq!(first.header("cache-control"), Some("public, max-age=3600"));
    let etag = first.header("etag").expect("an ETag").to_string();
    assert!(etag.starts_with('"') && etag.ends_with('"'), "{etag}");
    assert!(first.text.contains("cf-turnstile-response"));

    // the same content has the same ETag, also for the other render mode
    assert_eq!(
        get(&format!("{path}?render=explicit"), &[]).header("etag"),
        Some(etag.as_str())
    );

    // a conditional request gets 304 without the script, still with the headers
    for condition in [
        etag.clone(),
        format!("W/{etag}"),
        format!("\"other\", {etag}"),
        "*".into(),
    ] {
        let again = get(path, &[("If-None-Match", &condition)]);
        assert_eq!(again.status, 304, "{condition}");
        assert!(again.text.is_empty(), "{condition}");
        assert_eq!(again.header("etag"), Some(etag.as_str()));
        assert_eq!(again.header("cache-control"), Some("public, max-age=3600"));
    }
    // another version of the widget is sent in full
    let other = get(path, &[("If-None-Match", "\"another\"")]);
    assert_eq!((other.status, other.text), (200, first.text));

    // every other way stays out of the cache
    assert_eq!(p.challenge(None).header("cache-control"), Some("no-store"));
    for path in ["/healthz", "/nothing-here"] {
        assert_eq!(
            get(path, &[]).header("cache-control"),
            Some("no-store"),
            "{path}"
        );
    }
    let verify = send(p.api, "POST", "/v1/verify", &[], "{}");
    assert_eq!(verify.header("cache-control"), Some("no-store"));
}

#[test]
fn ip_lists_are_shown_and_refreshed_on_request_by_api_and_mcp() {
    let e = Env::new(&config());
    // the source changes while the service runs
    let content = std::sync::Arc::new(std::sync::Mutex::new(list_of(300, &[])));
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    let served = content.clone();
    std::thread::spawn(move || {
        for mut stream in server.incoming().map_while(Result::ok) {
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let _ = lines.next();
            for line in lines.map_while(Result::ok) {
                if line.is_empty() {
                    break;
                }
            }
            let body = served.lock().unwrap().clone();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let tor = format!("http://{address}/tor");
    let mut p = Program::start_with(&e, "", &[("TORWACHE_LIST_TOR", tor.as_str())]);
    p.wait_for("IP list tor: 300 entries");

    let listed = p.admin("GET", "/admin/v1/ip-lists", Value::Null);
    assert_eq!(listed.status, 200, "{}", listed.text);
    let lists = listed.json();
    assert_eq!(lists["ip_lists"].as_array().unwrap().len(), 1, "{lists}");
    assert_eq!(lists["ip_lists"][0]["name"], "tor");
    assert_eq!(lists["ip_lists"][0]["state"], "ok");
    assert_eq!(lists["ip_lists"][0]["entries"], 300);
    // an assistant sees the same
    assert_eq!(call(&p, "get_ip_lists", json!({})).unwrap(), lists);

    // "update now": the new content is taken over within seconds, not after the hours of the cycle
    *content.lock().unwrap() = list_of(400, &[]);
    let a = p.admin("POST", "/admin/v1/ip-lists/refresh", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(a.json()["requested"], json!(["tor"]));
    p.wait_for("IP list tor: 400 entries");
    assert_eq!(
        p.admin("GET", "/admin/v1/ip-lists", Value::Null).json()["ip_lists"][0]["entries"],
        400
    );

    *content.lock().unwrap() = list_of(500, &[]);
    let by_agent = call(&p, "refresh_ip_lists", json!({})).unwrap();
    assert_eq!(by_agent["requested"], json!(["tor"]));
    p.wait_for("IP list tor: 500 entries");
}

#[test]
fn refreshing_without_a_loaded_list_says_so() {
    let e = Env::new(&config());
    let p = Program::start(&e, "");
    let a = p.admin("POST", "/admin/v1/ip-lists/refresh", Value::Null);
    assert_eq!(a.status, 400, "{}", a.text);
    assert!(a.json()["error"].as_str().unwrap().contains("no IP list"));
    assert_eq!(
        p.admin("GET", "/admin/v1/ip-lists", Value::Null).json()["ip_lists"],
        json!([])
    );
}

/// The running program reports a sender that never reaches the hourly floor, in the management
/// API and in the log. Earlier hours are written through the same service with a set clock.
#[test]
fn a_sender_spread_over_a_day_is_reported_by_the_program() {
    const HOUR: u64 = 3_600_000;
    let e = Env::new(&config());
    let now = service::http::now_ms();
    let seeded = e.service();
    let send_at = |count: u32, time: u64| {
        for n in 0..count {
            contact(
                &seeded,
                &format!("10.0.{}.{}", n / 256, n % 256),
                false,
                time,
            )
            .unwrap();
        }
    };
    for day in 1..=3 {
        send_at(20, now - day * 24 * HOUR);
    }
    for ago in 1..=3 {
        send_at(99, now - ago * HOUR);
    }
    seeded.maintain(now);
    drop(seeded);

    let mut p = Program::start(&e, "127.0.0.1/32");
    for n in 0..99 {
        let from = format!("198.18.4.{n}");
        assert_eq!(p.challenge(Some(&from)).status, 200);
    }
    let all = p.admin("GET", "/admin/v1/stats", Value::Null);
    let surge = &all.json()["integrations"]["contact"]["surge"];
    assert_eq!(
        (&surge["hours"], &surge["challenges"], &surge["usual"]),
        (&json!(24), &json!(396), &json!(20)),
        "{surge}"
    );
    assert!(!all.text.contains("198.18.4."), "{}", all.text);
    let line = p.log_line("unusual traffic");
    assert!(line.contains("within 24 hours"), "{line}");
}
