//! Rejections by website, form and step in the stand-alone service: the real program over HTTP,
//! the management API and MCP, and an update of a database that has data already.

mod common;

use common::program::*;
use common::*;
use serde_json::{Value, json};
use service::db::Db;
use verification::{DAY_MS, RejectedCount, RejectionStep, Store};

const FOREIGN: &str = "https://copy.example.net";

fn rows(p: &Program, query: &str) -> Vec<Value> {
    let a = p.admin("GET", &format!("/admin/v1/rejections{query}"), Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    a.json()["rows"].as_array().unwrap().clone()
}

/// (hostname, form, step, reason, count), without the day.
fn short(rows: &[Value]) -> Vec<(String, String, String, String, u64)> {
    let text = |r: &Value, name: &str| r[name].as_str().unwrap().to_string();
    let mut out: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                text(r, "hostname"),
                text(r, "form"),
                text(r, "step"),
                text(r, "reason"),
                r["count"].as_u64().unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

fn ask(p: &Program, origin: &str, body: Value) -> Reply {
    let mut all = json!({"sitekey": "sk_contact_0001", "action": "contact"});
    all.as_object_mut()
        .unwrap()
        .extend(body.as_object().unwrap().clone());
    send(
        p.api,
        "POST",
        "/v1/challenge",
        &[("Origin", origin)],
        &all.to_string(),
    )
}

/// A token the way the widget fetches it, for a form with or without an id.
fn token_for(p: &Program, body: Value) -> String {
    let a = ask(p, ORIGIN_CONTACT, body);
    assert_eq!(a.status, 200, "{}", a.text);
    let challenge = a.json()["challenge"].as_str().unwrap().to_string();
    let nonce = compute(&challenge, a.json()["bits"].as_u64().unwrap() as u8);
    std::thread::sleep(std::time::Duration::from_millis(1600));
    let body = json!({"challenge": challenge, "nonce": nonce}).to_string();
    let a = send(
        p.api,
        "POST",
        "/v1/solve",
        &[("Origin", ORIGIN_CONTACT)],
        &body,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    a.json()["token"].as_str().unwrap().to_string()
}

#[test]
fn a_server_asks_for_the_rejections_per_website_form_and_step() {
    let e = Env::new(CONFIG);
    let p = Program::start(&e, "");
    // a foreign page starts the check; the widget tries three more times by itself
    assert_eq!(ask(&p, FOREIGN, json!({"form": "footer"})).status, 403);
    for _ in 0..3 {
        let again = ask(&p, FOREIGN, json!({"form": "footer", "retry": true}));
        assert_eq!(again.status, 403);
    }
    // the own form is submitted twice
    let token = token_for(&p, json!({"form": "popup"}));
    let first = p.verify(&token);
    assert_eq!(first.json()["form"], "popup", "{}", first.text);
    assert_eq!(p.verify(&token).json()["reason"], "used");
    // an embed without an id answers as before
    let plain = p.verify(&token_for(&p, json!({})));
    assert_eq!(plain.json()["success"], true, "{}", plain.text);
    assert!(plain.json().get("form").is_none(), "{}", plain.text);

    let expected = [
        ("copy.example.net", "footer", "check", "bad_origin", 1),
        ("www.example.org", "popup", "submit", "used", 1),
    ]
    .map(|(h, f, s, r, n)| (h.into(), f.into(), s.into(), r.into(), n));
    let seen = rows(&p, "?integration=contact");
    assert_eq!(short(&seen), expected);
    assert_eq!(seen[0]["integration"], "contact");
    assert_eq!(seen[0]["day"].as_u64().unwrap() % DAY_MS, 0);
    assert_eq!(rows(&p, "?integration=partner"), Vec::<Value>::new());
    assert_eq!(p.totals("contact")["bad_origin"], 1);
    assert_eq!(p.totals("contact")["retry"], 3);

    // MCP says the same, with the texts for people
    let over_mcp = call(&p, "get_rejections", json!({"integration": "contact"})).unwrap();
    assert_eq!(over_mcp["rows"].as_array().unwrap(), &seen);
    assert_eq!(over_mcp["names"]["used"]["text_de"], "Schon benutzt");
    assert!(call(&p, "get_rejections", json!({"integration": "nothing"})).is_err());
    assert!(call(&p, "get_rejections", json!({"site": "x"})).is_err());
    let unknown = p.admin("GET", "/admin/v1/rejections?site=x", Value::Null);
    assert_eq!(unknown.status, 400);
    // nothing without the management key
    let open = send(
        p.management.unwrap(),
        "GET",
        "/admin/v1/rejections",
        &[],
        "",
    );
    assert_eq!(open.status, 401);

    // and it is still there after a restart
    p.stop();
    let p = Program::start(&e, "");
    assert_eq!(short(&rows(&p, "")), expected);
}

#[test]
fn an_update_keeps_the_data_and_adds_the_table() {
    let e = Env::new(CONFIG);
    let p = Program::start(&e, "");
    assert_eq!(ask(&p, FOREIGN, json!({})).status, 403);
    let token = token_for(&p, json!({}));
    assert_eq!(p.verify(&token).json()["success"], true);
    let waiting = token_for(&p, json!({}));
    let before = p.totals("contact");
    p.stop();
    // the database as the version before left it: without the table
    let database = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
    database.execute_batch("DROP TABLE rejections").unwrap();
    let version: i64 = database
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    drop(database);

    let p = Program::start(&e, "");
    assert_eq!(p.totals("contact"), before, "earlier numbers stay");
    assert!(rows(&p, "").is_empty(), "the past is not broken down");
    assert_eq!(p.verify(&token).json()["reason"], "used");
    assert_eq!(p.verify(&waiting).json()["success"], true);
    assert_eq!(rows(&p, "").len(), 1);
    let database = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
    let after: i64 = database
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(after, version, "an older program can still open the file");
}

#[test]
fn rows_add_up_and_a_deleted_integration_keeps_them_as_long_as_its_numbers() {
    let e = Env::new(CONFIG);
    let db = Db::open(&e.path("torwache.db"), 10, T, || Ok(Vec::new())).unwrap();
    let day = T - T % DAY_MS;
    let row = |integration: &str, day| RejectedCount {
        integration: integration.into(),
        day,
        hostname: "copy.example.net".into(),
        form: "footer".into(),
        step: RejectionStep::Submit,
        reason: "used".into(),
        count: 2,
    };
    let old = day - 400 * DAY_MS;
    db.add_rejections(&[row("contact", day), row("gone", old), row("contact", old)])
        .unwrap();
    db.add_rejections(&[row("contact", day)]).unwrap();
    let kept = db.rejections(day, day + 1).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].count, 4);
    assert_eq!(kept[0].step, RejectionStep::Submit);

    // "gone" was deleted 30 days ago: its rows of the time before stay
    let database = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
    database
        .execute(
            "INSERT INTO changes (time_ms, actor, via, name, action, before, after)
             VALUES (?1, 'test', 'api', 'gone', 'remove', '{}', NULL)",
            [(day - 30 * DAY_MS) as i64],
        )
        .unwrap();
    db.forget_rejections(day - 396 * DAY_MS).unwrap();
    let left: Vec<String> = db
        .rejections(0, day + 1)
        .unwrap()
        .into_iter()
        .map(|r| r.integration)
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.contains(&"gone".to_string()));
}
