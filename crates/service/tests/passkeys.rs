//! Signing in to the management with a passkey: a setup link, sessions and what a session may
//! and may not do. The passkey is a software authenticator; the program is the real one.

mod common;

use service::db::access::CodeFor;

use common::authenticator::Authenticator;
use common::program::*;
use common::*;
use serde_json::{Value, json};
use service::manage::Failure;

const ORIGIN: &str = "http://localhost:5173";
const EVIL: &str = "https://evil.example.org";

fn start(e: &Env) -> Program {
    Program::start_with(e, "", &[("TORWACHE_ADMIN_ORIGIN", ORIGIN)])
}

fn request(p: &Program, method: &str, path: &str, headers: &[(&str, &str)], body: Value) -> Reply {
    let text = if body.is_null() {
        String::new()
    } else {
        body.to_string()
    };
    send(p.management.unwrap(), method, path, headers, &text)
}

/// `torwache_session=<value>` out of the answer that opened a session.
fn cookie(a: &Reply) -> String {
    let set = a
        .header("set-cookie")
        .unwrap_or_else(|| panic!("no cookie: {}", a.text));
    set.split(';').next().unwrap().to_string()
}

fn with_cookie<'a>(cookie: &'a str, origin: Option<&'a str>) -> Vec<(&'a str, &'a str)> {
    let mut headers = vec![("Cookie", cookie)];
    headers.extend(origin.map(|o| ("Origin", o)));
    headers
}

/// The first link comes from the log at the first start, as the operator sees it.
fn first_code(p: &mut Program) -> String {
    let line = p.log_line("/setup?code=");
    line.split_once("code=").unwrap().1.trim().to_string()
}

/// A link that a person who is signed in makes.
fn new_link(p: &Program, session: &str) -> String {
    let a = request(
        p,
        "POST",
        "/admin/v1/setup-links",
        &with_cookie(session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    a.json()["code"].as_str().unwrap().to_string()
}

fn register(p: &Program, auth: &mut Authenticator, code: &str, label: &str) -> Reply {
    let a = request(
        p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": code}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let credential = auth.create(&a.json()["options"]);
    request(
        p,
        "POST",
        "/admin/v1/auth/register",
        &[],
        json!({"code": code, "label": label, "credential": credential}),
    )
}

/// The first passkey, set up with the link of the log; returns the cookie of its session.
fn enroll_first(p: &mut Program, auth: &mut Authenticator, label: &str) -> String {
    let code = first_code(p);
    let a = register(p, auth, &code, label);
    assert_eq!(a.status, 200, "{}", a.text);
    cookie(&a)
}

/// One more passkey, set up with a link that the person with `session` made.
fn enroll_more(p: &Program, session: &str, auth: &mut Authenticator, label: &str) -> String {
    let code = new_link(p, session);
    let a = register(p, auth, &code, label);
    assert_eq!(a.status, 200, "{}", a.text);
    cookie(&a)
}

/// What the person with `session` sees as the history of the accesses.
fn access_history(p: &Program, session: &str) -> Vec<Value> {
    let a = request(
        p,
        "GET",
        "/admin/v1/access/changes",
        &with_cookie(session, None),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    a.json()["changes"].as_array().unwrap().clone()
}

fn login(p: &Program, auth: &mut Authenticator) -> Reply {
    let a = request(p, "POST", "/admin/v1/auth/login/options", &[], json!({}));
    assert_eq!(a.status, 200, "{}", a.text);
    let a = a.json();
    let credential = auth.get(&a["options"]);
    request(
        p,
        "POST",
        "/admin/v1/auth/login",
        &[],
        json!({"login_id": a["login_id"], "credential": credential}),
    )
}

fn authenticator(seed: u8) -> Authenticator {
    Authenticator::new(seed, "localhost", ORIGIN)
}

#[test]
fn a_setup_link_gives_a_passkey_and_a_session() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);

    // the first link is in the log, once and for 15 minutes
    let line = p.log_line("/setup?code=");
    assert!(
        line.contains(ORIGIN) && line.contains("15 minutes"),
        "{line}"
    );
    let code = line.split_once("code=").unwrap().1.trim().to_string();

    // nobody makes more links without a passkey: not without a login, and not with the
    // admin token that agents and scripts hold
    let a = request(&p, "POST", "/admin/v1/setup-links", &[], Value::Null);
    assert_eq!(a.status, 401, "{}", a.text);
    let a = p.admin("POST", "/admin/v1/setup-links", Value::Null);
    assert_eq!(a.status, 403, "{}", a.text);

    // a made-up code says no more than "not valid"
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": "made-up"}),
    );
    assert_eq!(a.status, 400, "{}", a.text);
    assert!(a.json()["error"].as_str().unwrap().contains("setup link"));

    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": code}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let options = a.json()["options"].clone();
    assert_eq!(options["rp"]["id"], "localhost");
    assert!(options["challenge"].as_str().unwrap().len() >= 32);
    assert_eq!(options["pubKeyCredParams"][0]["alg"], -7);
    assert_eq!(
        options["authenticatorSelection"]["userVerification"],
        "required"
    );
    assert_eq!(options["authenticatorSelection"]["residentKey"], "required");
    assert_eq!(options["attestation"], "none");

    let mut phone = authenticator(7);
    let credential = phone.create(&options);
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/register",
        &[],
        json!({"code": code, "label": "Phone of the office", "credential": credential}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(a.json()["label"], "Phone of the office");
    // not readable by a page, not sent from another site, only to the management
    let set = a.header("set-cookie").unwrap();
    for part in ["HttpOnly", "SameSite=Strict", "Path=/admin"] {
        assert!(set.contains(part), "{set}");
    }
    assert!(
        !set.contains("Secure"),
        "an http origin cannot have it: {set}"
    );
    let session = cookie(&a);

    // the link works once
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": code}),
    );
    assert_eq!(a.status, 400, "{}", a.text);

    // the session reads
    let a = request(
        &p,
        "GET",
        "/admin/v1/integrations",
        &with_cookie(&session, None),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let a = request(
        &p,
        "GET",
        "/admin/v1/auth/session",
        &with_cookie(&session, None),
        Value::Null,
    );
    assert_eq!(a.json()["kind"], "session");
    assert_eq!(a.json()["actor"], "Phone of the office");
    let a = p.admin("GET", "/admin/v1/auth/session", Value::Null);
    assert_eq!(a.json()["kind"], "token");
    assert_eq!(a.json()["actor"], "admin token");

    // and writes only from the own page: a form on another site carries the cookie, too
    let change = json!({"pow": {"bits": 11}});
    for origin in [None, Some(EVIL)] {
        let a = request(
            &p,
            "PATCH",
            "/admin/v1/defaults",
            &with_cookie(&session, origin),
            change.clone(),
        );
        assert_eq!(a.status, 403, "{origin:?}: {}", a.text);
    }
    let a = request(
        &p,
        "PATCH",
        "/admin/v1/defaults",
        &with_cookie(&session, Some(ORIGIN)),
        change,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let changes = p
        .admin("GET", "/admin/v1/changes?limit=1", Value::Null)
        .json();
    assert_eq!(changes["changes"][0]["actor"], "Phone of the office");

    // agents use the token; MCP takes no session
    let a = request(
        &p,
        "POST",
        "/mcp",
        &with_cookie(&session, None),
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    );
    assert_eq!(a.status, 401, "{}", a.text);

    // a wrong cookie is no session
    let a = request(
        &p,
        "GET",
        "/admin/v1/integrations",
        &with_cookie("torwache_session=0123", None),
        Value::Null,
    );
    assert_eq!(a.status, 401);

    // a person who is signed in makes the next link
    let a = request(
        &p,
        "POST",
        "/admin/v1/setup-links",
        &with_cookie(&session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let link = a.json();
    let next = link["code"].as_str().unwrap();
    assert_eq!(link["url"], format!("{ORIGIN}/setup?code={next}"));
    let left = link["expires"].as_u64().unwrap() as i64 - http_now() as i64;
    assert!((14 * 60_000..=15 * 60_000).contains(&left), "{left}");
    // the same cookie from another site makes none
    let a = request(
        &p,
        "POST",
        "/admin/v1/setup-links",
        &with_cookie(&session, Some(EVIL)),
        Value::Null,
    );
    assert_eq!(a.status, 403, "{}", a.text);
}

fn http_now() -> u64 {
    service::http::now_ms()
}

#[test]
fn a_login_needs_a_fresh_signature_of_a_known_passkey() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let session = enroll_first(&mut p, &mut phone, "Phone");

    // logging out ends the session
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/logout",
        &with_cookie(&session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 204, "{}", a.text);
    assert!(a.header("set-cookie").unwrap().contains("Max-Age=0"));
    let a = request(
        &p,
        "GET",
        "/admin/v1/integrations",
        &with_cookie(&session, None),
        Value::Null,
    );
    assert_eq!(a.status, 401);

    let a = login(&p, &mut phone);
    assert_eq!(a.status, 200, "{}", a.text);
    let again = cookie(&a);
    let a = request(
        &p,
        "GET",
        "/admin/v1/integrations",
        &with_cookie(&again, None),
        Value::Null,
    );
    assert_eq!(a.status, 200);

    // every way to fail says the same
    let said = |a: &Reply| {
        assert_eq!(a.status, 401, "{}", a.text);
        a.json()["error"].as_str().unwrap().to_string()
    };
    let options =
        |p: &Program| request(p, "POST", "/admin/v1/auth/login/options", &[], json!({})).json();

    // the same answer twice
    let o = options(&p);
    let credential = phone.get(&o["options"]);
    let body = json!({"login_id": o["login_id"], "credential": credential});
    let a = request(&p, "POST", "/admin/v1/auth/login", &[], body.clone());
    assert_eq!(a.status, 200, "{}", a.text);
    let reason = said(&request(&p, "POST", "/admin/v1/auth/login", &[], body));

    // a page of another site
    let mut fake = authenticator(7);
    fake.origin = EVIL.into();
    fake.counter = 10;
    assert_eq!(said(&login(&p, &mut fake)), reason);

    // without the person at the device
    let o = options(&p);
    let credential = phone.sign(&o["options"], 0x01);
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/login",
        &[],
        json!({"login_id": o["login_id"], "credential": credential}),
    );
    assert_eq!(said(&a), reason);

    // a changed signature
    let o = options(&p);
    let mut credential = phone.get(&o["options"]);
    let signature = credential["response"]["signature"]
        .as_str()
        .unwrap()
        .to_string();
    let flipped = if signature.ends_with('A') { 'B' } else { 'A' };
    credential["response"]["signature"] =
        format!("{}{flipped}", &signature[..signature.len() - 1]).into();
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/login",
        &[],
        json!({"login_id": o["login_id"], "credential": credential}),
    );
    assert_eq!(said(&a), reason);

    // a passkey that was never set up
    assert_eq!(said(&login(&p, &mut authenticator(9))), reason);

    // a login that was never started
    let o = options(&p);
    let credential = phone.get(&o["options"]);
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/login",
        &[],
        json!({"login_id": "0123", "credential": credential}),
    );
    assert_eq!(said(&a), reason);

    // a copy of the passkey: its counter goes back
    let mut copy = authenticator(7);
    copy.counter = 0;
    assert_eq!(said(&login(&p, &mut copy)), reason);
    // the real one goes on
    phone.counter += 5;
    assert_eq!(login(&p, &mut phone).status, 200);
}

#[test]
fn passkeys_are_listed_and_taken_away_with_their_sessions() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let mut laptop = authenticator(8);
    let phone_session = enroll_first(&mut p, &mut phone, "Phone");
    let laptop_session = enroll_more(&p, &phone_session, &mut laptop, "Laptop");

    let a = my_passkeys(&p, &phone_session);
    assert_eq!(a.status, 200, "{}", a.text);
    let list = a.json();
    let labels: Vec<&str> = list["passkeys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["label"].as_str().unwrap())
        .collect();
    // the first link names the person; their first passkey has a plain name
    assert_eq!(labels, ["Passkey", "Laptop"]);
    let laptop_id = list["passkeys"][1]["id"].as_str().unwrap().to_string();
    assert!(list["passkeys"][0]["created"].as_u64().unwrap() > 1_700_000_000_000);
    // never the key itself
    assert!(!a.text.contains("public"), "{}", a.text);

    // the admin token, which agents hold, neither reads nor changes who may sign in
    let path = format!("/admin/v1/passkeys/{laptop_id}");
    for (method, path) in [
        ("GET", "/admin/v1/people"),
        ("DELETE", path.as_str()),
        ("GET", "/admin/v1/access/changes"),
    ] {
        let a = p.admin(method, path, Value::Null);
        assert_eq!(a.status, 403, "{method} {path}: {}", a.text);
    }

    // a leftover link does not set up the same device twice
    let code = new_link(&p, &phone_session);
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": code}),
    );
    let options = a.json()["options"].clone();
    assert_eq!(options["excludeCredentials"].as_array().unwrap().len(), 2);

    let a = request(
        &p,
        "DELETE",
        &path,
        &with_cookie(&phone_session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let a = request(
        &p,
        "DELETE",
        &path,
        &with_cookie(&phone_session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 404, "{}", a.text);
    let a = request(
        &p,
        "GET",
        "/admin/v1/integrations",
        &with_cookie(&laptop_session, None),
        Value::Null,
    );
    assert_eq!(a.status, 401, "its sessions end with it");
    assert_eq!(login(&p, &mut laptop).status, 401);

    // the last passkey stays: without it nobody could sign in any more
    let last = list["passkeys"][0]["id"].as_str().unwrap();
    let a = request(
        &p,
        "DELETE",
        &format!("/admin/v1/passkeys/{last}"),
        &with_cookie(&phone_session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 400, "{}", a.text);
    assert!(a.json()["error"].as_str().unwrap().contains("last"));
    let a = request(
        &p,
        "GET",
        "/admin/v1/integrations",
        &with_cookie(&phone_session, None),
        Value::Null,
    );
    assert_eq!(a.status, 200);
}

#[test]
fn the_history_names_who_made_a_link_and_who_gained_or_lost_access() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let mut laptop = authenticator(8);
    let phone_session = enroll_first(&mut p, &mut phone, "Phone");
    let laptop_session = enroll_more(&p, &phone_session, &mut laptop, "Laptop");
    let list = my_passkeys(&p, &phone_session).json();
    let laptop_id = list["passkeys"][1]["id"].as_str().unwrap().to_string();
    let a = request(
        &p,
        "DELETE",
        &format!("/admin/v1/passkeys/{laptop_id}"),
        &with_cookie(&phone_session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let _ = laptop_session;

    // newest first: who, how, what; times are real
    let history = access_history(&p, &phone_session);
    let shown: Vec<(&str, &str, &str, &str, &str, &str)> = history
        .iter()
        .map(|c| {
            (
                c["actor"].as_str().unwrap(),
                c["via"].as_str().unwrap(),
                c["action"].as_str().unwrap(),
                c["what"].as_str().unwrap(),
                c["label"].as_str().unwrap_or(""),
                c["linked_by"].as_str().unwrap_or(""),
            )
        })
        .collect();
    // a new passkey names who made the link it was set up with
    assert_eq!(
        shown,
        [
            ("Phone", "api", "remove", "passkey", "Laptop", ""),
            ("Phone", "api", "create", "passkey", "Laptop", "Phone"),
            ("Phone", "api", "create", "setup_link", "", ""),
            ("Phone", "api", "create", "person", "Phone", "start-up"),
            ("start-up", "log", "create", "setup_link", "", ""),
        ]
    );
    assert!(history[0]["time"].as_u64().unwrap() > 1_700_000_000_000);
    // no code, no key, no digest anywhere in it
    let text = serde_json::to_string(&history).unwrap();
    assert!(!text.contains("code") && !text.contains("public"), "{text}");

    // it is not mixed into the history of the settings, and not to be asked for there
    let a = p.admin("GET", "/admin/v1/changes?integration=@access", Value::Null);
    assert_eq!(a.status, 404, "{}", a.text);
    let settings = p.admin("GET", "/admin/v1/changes", Value::Null).json();
    assert!(
        settings["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["actor"] != "start-up" && c.get("what").is_none()),
        "{settings}"
    );
}

#[test]
fn an_assistant_has_no_tool_for_access() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let _ = enroll_first(&mut p, &mut authenticator(7), "Phone");
    for tool in ["create_setup_link", "list_passkeys", "remove_passkey"] {
        let a = mcp(
            &p,
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                   "params": {"name": tool, "arguments": {}}}),
        );
        assert_eq!(
            a.json()["error"]["message"],
            "there is no such tool",
            "{tool}"
        );
    }
    let a = mcp(
        &p,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list"}),
    )
    .json();
    let text = a["result"]["tools"].to_string();
    assert!(
        !text.contains("passkey") && !text.contains("setup"),
        "{text}"
    );
}

#[test]
fn the_link_of_the_log_comes_only_while_nobody_can_sign_in() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let _ = enroll_first(&mut p, &mut authenticator(7), "Phone");
    p.stop();
    let p = start(&e);
    assert!(
        p.seen.iter().all(|l| !l.contains("/setup?code=")),
        "{:?}",
        p.seen
    );
    drop(p);

    // without any passkey, a restart gives a new link
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let first = first_code(&mut p);
    p.stop();
    let mut p = start(&e);
    assert_ne!(first_code(&mut p), first);
}

#[test]
fn a_session_outlives_a_restart_but_not_its_time() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let session = enroll_first(&mut p, &mut phone, "Phone");
    p.stop();
    let p = start(&e);
    let a = request(
        &p,
        "GET",
        "/admin/v1/integrations",
        &with_cookie(&session, None),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    drop(p);

    // with a clock of our own: eight hours without use, seven days at most, 15 minutes for a link
    const HOUR: u64 = 3_600_000;
    let service = e.service().with_admin_origin(ORIGIN).unwrap();
    let token = |label: &str, auth: &mut Authenticator, now: u64| {
        let anyone = CodeFor {
            person_id: None,
            name: None,
        };
        let link = service.create_setup_link(anyone, now, &tester()).unwrap();
        let code = link["code"].as_str().unwrap();
        let options = service.registration_options(code, now).unwrap();
        let credential = auth.create(&options["options"]);
        service
            .register(code, label, &credential, now)
            .unwrap()
            .token
    };
    let mut laptop = authenticator(8);
    let t = T + 10 * 24 * HOUR;
    let first = token("Laptop", &mut laptop, t);
    assert!(service.session(&first, t + 7 * HOUR).unwrap().is_some());
    // used within the eight hours, so it goes on
    assert!(service.session(&first, t + 14 * HOUR).unwrap().is_some());
    assert!(service.session(&first, t + 23 * HOUR).unwrap().is_none());
    let second = token("Laptop 2", &mut authenticator(9), t);
    // in daily use, every seven hours, it is still good on the last day
    for visit in 1..24 {
        assert!(
            service
                .session(&second, t + visit * 7 * HOUR)
                .unwrap()
                .is_some()
        );
    }
    assert!(
        service
            .session(&second, t + 7 * 24 * HOUR + 1)
            .unwrap()
            .is_none()
    );

    let anyone = CodeFor {
        person_id: None,
        name: None,
    };
    let link = service.create_setup_link(anyone, t, &tester()).unwrap();
    let code = link["code"].as_str().unwrap();
    assert!(
        service
            .registration_options(code, t + 15 * 60_000 + 1)
            .is_err()
    );
    assert!(matches!(
        service.registration_options("nonsense", t),
        Err(Failure::Invalid(_))
    ));
}

#[test]
fn passkeys_are_off_without_an_origin() {
    let e = Env::new(CONFIG);
    let p = Program::start(&e, "");
    assert!(p.seen.iter().all(|l| !l.contains("/setup?code=")));
    let a = request(&p, "POST", "/admin/v1/auth/login/options", &[], json!({}));
    assert_eq!(a.status, 404, "{}", a.text);
}

#[test]
fn the_origin_must_be_a_secure_page_or_localhost() {
    let e = Env::new(CONFIG);
    for (origin, fine) in [
        ("https://torwache.example.org", true),
        ("https://torwache.example.org:8443", true),
        ("http://localhost:5173", true),
        ("http://torwache.example.org", false),
        ("https://torwache.example.org/path", false),
        ("torwache.example.org", false),
    ] {
        let result = e.service().with_admin_origin(origin);
        assert_eq!(result.is_ok(), fine, "{origin}");
    }
}

/// What the operator runs on the machine of the service (`docker exec … torwache recovery-link`).
fn recovery_link(e: &Env, origin: &str) -> std::process::Output {
    let mut command = command(e);
    command.arg("recovery-link");
    if !origin.is_empty() {
        command.env("TORWACHE_ADMIN_ORIGIN", origin);
    }
    command.output().unwrap()
}

#[test]
fn a_lost_passkey_is_replaced_with_a_link_from_the_machine_itself() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut lost = authenticator(7);
    let _ = enroll_first(&mut p, &mut lost, "Phone");

    // the way back is not one for agents: the admin token still reaches no access
    assert_eq!(
        p.admin("POST", "/admin/v1/setup-links", Value::Null).status,
        403
    );

    // whoever can run a command on the machine gets a link, also while the service runs
    let out = recovery_link(&e, ORIGIN);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stdout).unwrap();
    let url = said.lines().find(|l| l.contains("/setup?code=")).unwrap();
    assert!(url.starts_with(ORIGIN), "{said}");
    let code = url.split_once("code=").unwrap().1.trim().to_string();

    // the new device is set up with it, and then the lost one can go
    let mut found = authenticator(8);
    let a = register(&p, &mut found, &code, "New phone");
    assert_eq!(a.status, 200, "{}", a.text);
    let session = cookie(&a);
    let list = request(
        &p,
        "GET",
        "/admin/v1/people",
        &with_cookie(&session, None),
        Value::Null,
    )
    .json();
    assert_eq!(list["people"].as_array().unwrap().len(), 2, "{list}");
    let old = list["people"][0]["id"].as_str().unwrap();
    let a = request(
        &p,
        "DELETE",
        &format!("/admin/v1/people/{old}"),
        &with_cookie(&session, Some(ORIGIN)),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(login(&p, &mut lost).status, 401);
    assert_eq!(login(&p, &mut found).status, 200);

    // the history says who made the link and for which passkey
    let history = access_history(&p, &session);
    let entry = history
        .iter()
        .find(|c| c["via"] == "cli")
        .unwrap_or_else(|| panic!("{history:?}"));
    assert_eq!(
        (entry["actor"].as_str(), entry["what"].as_str()),
        (Some("operator"), Some("setup_link"))
    );
    let added = history
        .iter()
        .find(|c| c["label"] == "New phone" && c["action"] == "create")
        .unwrap();
    assert_eq!(added["linked_by"], "operator");
}

#[test]
fn the_recovery_link_needs_a_database_and_an_address_of_the_page() {
    let e = Env::new(CONFIG);
    // no database yet: it is not made up out of nothing
    let out = recovery_link(&e, ORIGIN);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no database"));
    assert!(!std::path::Path::new(&e.path("torwache.db")).exists());

    let mut p = start(&e);
    let _ = enroll_first(&mut p, &mut authenticator(7), "Phone");
    p.stop();
    let out = recovery_link(&e, "");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("TORWACHE_ADMIN_ORIGIN"));
    // another word after the command is a mistake, not a start of the service
    let out = command(&e).args(["recovery-link", "now"]).output().unwrap();
    assert!(!out.status.success());
}

/// The passkeys of the signed-in person, in the shape of the answer.
fn my_passkeys(p: &Program, session: &str) -> common::program::Reply {
    let mut a = request(
        p,
        "GET",
        "/admin/v1/people",
        &with_cookie(session, None),
        Value::Null,
    );
    if a.status == 200 {
        let people = a.json()["people"].clone();
        let me = people
            .as_array()
            .unwrap()
            .iter()
            .find(|person| person["me"] == true)
            .unwrap();
        a.text = json!({"passkeys": me["passkeys"]}).to_string();
    }
    a
}

#[test]
fn a_recovery_link_gives_the_own_name_one_more_passkey() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut lost = authenticator(1);
    enroll_first(&mut p, &mut lost, "Alex");

    let out = recovery_link(&e, ORIGIN);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stdout).unwrap();
    let code = said
        .split_once("code=")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_string();

    let options = request(
        &p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": code}),
    );
    assert_eq!(options.json()["kind"], "recovery", "{}", options.text);

    let mut found = authenticator(2);
    let a = register(&p, &mut found, &code, "Alex");
    assert_eq!(a.status, 200, "{}", a.text);
    let list = request(
        &p,
        "GET",
        "/admin/v1/people",
        &with_cookie(&cookie(&a), None),
        Value::Null,
    )
    .json();
    let people = list["people"].as_array().unwrap();
    assert_eq!(people.len(), 1, "{list}");
    assert_eq!(people[0]["passkeys"].as_array().unwrap().len(), 2, "{list}");
}

#[test]
fn many_started_sign_ins_do_not_keep_a_person_out() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let session = enroll_first(&mut p, &mut phone, "Alex Example");
    let options = |p: &Program| {
        let a = request(p, "POST", "/admin/v1/auth/login/options", &[], json!({}));
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()
    };

    // the person has started, then many others start and never finish
    let begun = options(&p);
    for _ in 0..1100 {
        options(&p);
    }

    // what was begun before is still good, and so is a new sign-in
    let credential = phone.get(&begun["options"]);
    let a = request(
        &p,
        "POST",
        "/admin/v1/auth/login",
        &[],
        json!({"login_id": begun["login_id"], "credential": credential}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let a = login(&p, &mut phone);
    assert_eq!(a.status, 200, "{}", a.text);

    // setting up one more passkey is not held up either
    enroll_more(&p, &session, &mut authenticator(8), "Laptop");
}

#[test]
fn an_answer_counts_once_also_for_a_passkey_without_a_counter() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    enroll_first(&mut p, &mut phone, "Alex Example");
    let a = request(&p, "POST", "/admin/v1/auth/login/options", &[], json!({}));
    let begun = a.json();
    let credential = phone.sign(&begun["options"], 0x05);
    let send = |login_id: &str| {
        request(
            &p,
            "POST",
            "/admin/v1/auth/login",
            &[],
            json!({"login_id": login_id, "credential": credential}),
        )
    };
    let id = begun["login_id"].as_str().unwrap();
    let a = send(id);
    assert_eq!(a.status, 200, "{}", a.text);
    for again in [id.to_string(), id.to_uppercase()] {
        let a = send(&again);
        assert_eq!(a.status, 401, "{}", a.text);
    }
}
