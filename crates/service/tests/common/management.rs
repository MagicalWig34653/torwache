//! Helpers for tests that sign in to the management like the page does.

use serde_json::{Value, json};

use super::authenticator::Authenticator;
use super::program::*;
use super::Env;

pub const PAGE: &str = "http://localhost:5173";

pub fn start(e: &Env) -> Program {
    Program::start_with(e, "", &[("TORWACHE_ADMIN_ORIGIN", PAGE)])
}

pub fn authenticator(seed: u8) -> Authenticator {
    Authenticator::new(seed, "localhost", PAGE)
}

pub fn raw(p: &Program, method: &str, path: &str, headers: &[(&str, &str)], body: Value) -> Reply {
    let text = if body.is_null() {
        String::new()
    } else {
        body.to_string()
    };
    send(p.management.unwrap(), method, path, headers, &text)
}

/// A request of a signed-in page.
pub fn as_person(p: &Program, session: &str, method: &str, path: &str, body: Value) -> Reply {
    raw(
        p,
        method,
        path,
        &[("Cookie", session), ("Origin", PAGE)],
        body,
    )
}

/// `torwache_session=<value>` out of the answer that opened a session.
pub fn cookie(a: &Reply) -> String {
    let set = a
        .header("set-cookie")
        .unwrap_or_else(|| panic!("no cookie: {}", a.text));
    set.split(';').next().unwrap().to_string()
}

pub fn first_code(p: &mut Program) -> String {
    let line = p.log_line("/setup?code=");
    line.split_once("code=").unwrap().1.trim().to_string()
}

pub fn register(p: &Program, auth: &mut Authenticator, code: &str, name: &str) -> Reply {
    let a = raw(
        p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": code}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let credential = auth.create(&a.json()["options"]);
    raw(
        p,
        "POST",
        "/admin/v1/auth/register",
        &[],
        json!({"code": code, "label": name, "credential": credential}),
    )
}

/// The first person, set up with the link of the log; returns the cookie of the session.
pub fn enroll_first(p: &mut Program, auth: &mut Authenticator, name: &str) -> String {
    let code = first_code(p);
    let a = register(p, auth, &code, name);
    assert_eq!(a.status, 200, "{}", a.text);
    cookie(&a)
}

/// The code of a new link that `session` makes: `{}` for an own passkey, `{"name": ..}` to
/// invite a person.
pub fn link(p: &Program, session: &str, body: Value) -> String {
    let a = as_person(p, session, "POST", "/admin/v1/setup-links", body);
    assert_eq!(a.status, 200, "{}", a.text);
    a.json()["code"].as_str().unwrap().to_string()
}

pub fn people(p: &Program, session: &str) -> Vec<Value> {
    let a = as_person(p, session, "GET", "/admin/v1/people", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    a.json()["people"].as_array().unwrap().clone()
}
