//! A deleted integration stays visible for 13 months with its statistics and changes, over the
//! management API and MCP alike, and is gone after that.

mod common;

use common::program::*;
use common::*;
use serde_json::{Value, json};

const DAY_MS: i64 = 24 * 3_600_000;
const KEPT_DAYS: i64 = 396;

fn get(p: &Program, path: &str) -> Value {
    let a = p.admin("GET", path, Value::Null);
    assert_eq!(a.status, 200, "{path}: {}", a.text);
    a.json()
}

/// Lets `days` pass: everything written so far moves that far into the past.
fn age(e: &Env, days: i64) {
    let database = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
    database
        .busy_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    for table in ["changes", "numbers"] {
        database
            .execute(
                &format!("UPDATE {table} SET time_ms = time_ms - ?1"),
                [days * DAY_MS],
            )
            .unwrap();
    }
}

fn removed_names(list: &Value) -> Vec<&str> {
    list["removed"]
        .as_array()
        .expect("removed is a list")
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect()
}

#[test]
fn a_deleted_integration_is_shown_for_13_months_and_then_no_more() {
    let e = Env::new(CONFIG);
    e.write("shop_secret", "secret-shop-0123456789abcdef");
    let p = Program::start(&e, "");
    let body = json!({"title": "Shop form", "hosts": ["shop.example.org"],
                      "secret_file": e.path("shop_secret")});
    let a = p.admin("PATCH", "/admin/v1/integrations/shop", body.clone());
    assert_eq!(a.status, 200, "{}", a.text);
    let sitekey = a.json()["integration"]["sitekey"].clone();
    let asked = p.ask(sitekey.as_str().unwrap(), "https://shop.example.org", &[]);
    assert_eq!(asked.status, 200, "{}", asked.text);
    // never used: there are no numbers that could keep it in sight
    let a = p.admin(
        "PATCH",
        "/admin/v1/integrations/unused",
        json!({"hosts": ["unused.example.org"], "secret_file": e.path("shop_secret")}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(get(&p, "/admin/v1/integrations")["removed"], json!([]));

    for name in ["shop", "unused"] {
        let a = p.admin(
            "DELETE",
            &format!("/admin/v1/integrations/{name}"),
            Value::Null,
        );
        assert_eq!(a.status, 200, "{}", a.text);
    }
    age(&e, KEPT_DAYS - 1);

    // API: listed apart from the current ones, newest first
    let list = get(&p, "/admin/v1/integrations");
    assert_eq!(removed_names(&list), ["unused", "shop"]);
    let shop = &list["removed"][1];
    assert_eq!(shop["title"], "Shop form");
    assert_eq!(shop["state"], "removed");
    let removed_at = shop["removed_at"].as_i64().unwrap();
    assert_eq!(
        shop["visible_until"].as_i64().unwrap(),
        removed_at + KEPT_DAYS * DAY_MS
    );
    assert!(
        !list["integrations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["name"] == "shop")
    );

    // only statistics and changes: no settings, no keys, and no integration to ask for
    let mut fields: Vec<&str> = shop
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        ["name", "removed_at", "state", "title", "visible_until"]
    );
    let a = p.admin("GET", "/admin/v1/integrations/shop", Value::Null);
    assert_eq!(a.status, 404, "{}", a.text);

    let all = "/admin/v1/stats?resolution=day&from=0";
    let stats = get(&p, all);
    assert_eq!(stats["integrations"]["shop"]["removed"], true);
    assert_eq!(stats["integrations"]["shop"]["totals"]["challenge"], 1);
    assert_eq!(stats["integrations"]["unused"]["removed"], true);
    // without numbers in the span asked for it is still there, not unknown
    for name in ["shop", "unused"] {
        let stats = get(&p, &format!("/admin/v1/stats?integration={name}"));
        assert_eq!(stats["integrations"][name]["removed"], true);
        assert_eq!(stats["integrations"][name]["passed"], 0);
        assert_eq!(stats["integrations"].as_object().unwrap().len(), 1);
    }
    let changes = get(&p, "/admin/v1/changes?integration=shop");
    assert_eq!(changes["changes"][0]["action"], "remove");

    // MCP says the same
    let over_mcp = call(&p, "list_integrations", json!({})).unwrap();
    assert_eq!(over_mcp["removed"], list["removed"]);
    assert!(call(&p, "get_integration", json!({"name": "shop"})).is_err());
    let over_mcp = call(&p, "get_stats", json!({"integration": "shop"})).unwrap();
    assert_eq!(over_mcp["integrations"]["shop"]["removed"], true);
    let over_mcp = call(&p, "list_changes", json!({"integration": "shop"})).unwrap();
    assert_eq!(over_mcp["changes"][0]["action"], "remove");
    // and a deleted one can neither be changed nor deleted
    assert!(
        call(
            &p,
            "update_integration",
            json!({"name": "shop", "settings": {}})
        )
        .is_err()
    );
    assert!(call(&p, "delete_integration", json!({"name": "shop"})).is_err());
    let a = p.admin("POST", "/admin/v1/integrations/shop/secret", Value::Null);
    assert_eq!(a.status, 404, "{}", a.text);

    // the name is free again; then it is a current one and no deleted one
    call(
        &p,
        "create_integration",
        json!({"name": "unused", "settings": {"hosts": ["unused.example.org"]}}),
    )
    .unwrap();
    assert_eq!(removed_names(&get(&p, "/admin/v1/integrations")), ["shop"]);

    // after 13 months it is gone everywhere, also before anything was cleared away
    age(&e, 1);
    assert_eq!(get(&p, "/admin/v1/integrations")["removed"], json!([]));
    assert_eq!(get(&p, all)["integrations"]["shop"], Value::Null);
    let a = p.admin("GET", "/admin/v1/stats?integration=shop", Value::Null);
    assert_eq!(a.status, 404, "{}", a.text);
    assert_eq!(
        get(&p, "/admin/v1/changes?integration=shop")["changes"],
        json!([])
    );
    assert_eq!(
        call(&p, "list_integrations", json!({})).unwrap()["removed"],
        json!([])
    );
    assert!(call(&p, "get_stats", json!({"integration": "shop"})).is_err());
    assert_eq!(
        call(&p, "list_changes", json!({"integration": "shop"})).unwrap()["changes"],
        json!([])
    );
}

/// Day rows of the challenges of one integration, as they are stored.
fn stored_days(e: &Env, integration: &str) -> i64 {
    let database = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
    database
        .busy_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    database
        .query_row(
            "SELECT count(*) FROM numbers
             WHERE integration = ?1 AND resolution = 'day' AND name = 'challenge'",
            [integration],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn what_happened_before_the_deletion_stays_as_long_as_the_deleted_integration() {
    let e = Env::new(CONFIG);
    e.write("shop_secret", "secret-shop-0123456789abcdef");
    let p = Program::start(&e, "");
    let sitekeys = ["shop", "news"].map(|name| {
        let host = format!("{name}.example.org");
        let body = json!({"hosts": [host], "secret_file": e.path("shop_secret")});
        let a = p.admin("PATCH", &format!("/admin/v1/integrations/{name}"), body);
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()["integration"]["sitekey"].clone()
    });
    let visit = |p: &Program| {
        for (sitekey, name) in sitekeys.iter().zip(["shop", "news"]) {
            let origin = format!("https://{name}.example.org");
            let asked = p.ask(sitekey.as_str().unwrap(), &origin, &[]);
            assert_eq!(asked.status, 200, "{}", asked.text);
        }
        // asking for numbers also stores what was counted
        get(p, "/admin/v1/stats");
    };
    visit(&p);
    age(&e, 300);
    visit(&p);
    let a = p.admin("DELETE", "/admin/v1/integrations/shop", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);

    let shown = |p: &Program| {
        let stats = get(p, "/admin/v1/stats?resolution=day&from=0&integration=shop");
        let changes = get(p, "/admin/v1/changes?integration=shop");
        let actions: Vec<String> = changes["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["action"].as_str().unwrap().into())
            .collect();
        (
            stats["integrations"]["shop"]["totals"]["challenge"].clone(),
            actions,
        )
    };
    // on the day of the deletion, and below 200 days later: the same
    assert_eq!(
        shown(&p),
        (json!(2), vec!["remove".into(), "create".into()])
    );

    // 200 days on: the first visit and the creation are 500 days old, the deletion only 200
    age(&e, 200);
    p.stop();
    let p = Program::start(&e, "");
    // the start clears away: a current integration keeps 13 months and no more
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while stored_days(&e, "news") > 1 {
        assert!(std::time::Instant::now() < deadline, "nothing cleared away");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    assert_eq!(
        shown(&p),
        (json!(2), vec!["remove".into(), "create".into()])
    );
    assert_eq!(
        get(&p, "/admin/v1/changes?integration=news")["changes"],
        json!([])
    );
    let all = get(&p, "/admin/v1/changes?limit=100");
    assert_eq!(all["changes"].as_array().unwrap().len(), 2, "{all}");

    // 397 days after the deletion all of it is gone
    age(&e, 197);
    assert_eq!(
        get(&p, "/admin/v1/changes?integration=shop")["changes"],
        json!([])
    );
    let a = p.admin("GET", "/admin/v1/stats?integration=shop", Value::Null);
    assert_eq!(a.status, 404, "{}", a.text);
}
