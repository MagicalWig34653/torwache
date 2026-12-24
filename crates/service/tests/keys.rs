//! The secret key of an integration: made by the service, shown once, stored encrypted; and the
//! names, defaults and IP lists the management page shows.

mod common;

use common::program::*;
use common::*;
use serde_json::{Value, json};

fn create(p: &Program, name: &str, extra: Value) -> Value {
    let mut body = json!({"hosts": ["shop.example.org"], "min_age": {"seconds": 0.5}});
    for (k, v) in extra.as_object().unwrap() {
        body[k] = v.clone();
    }
    let a = p.admin("PATCH", &format!("/admin/v1/integrations/{name}"), body);
    assert_eq!(a.status, 200, "{}", a.text);
    a.json()
}

fn solve(p: &Program, sitekey: &str) -> String {
    p.token_of(sitekey, "https://shop.example.org")
}

#[test]
fn a_new_integration_gets_a_secret_that_is_shown_once_and_can_be_renewed() {
    let e = Env::new(CONFIG);
    let p = Program::start(&e, "");

    // a preview makes no key
    let a = p.admin(
        "PATCH",
        "/admin/v1/integrations/shop?dry_run=true",
        json!({"hosts": ["shop.example.org"], "title": "Kasse & Co"}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(a.json()["secret"], Value::Null, "{}", a.text);
    assert_eq!(a.json()["integration"]["title"], "Kasse & Co");

    let made = create(&p, "shop", json!({"title": "Kasse & Co"}));
    let secret = made["secret"].as_str().expect("shown once").to_string();
    assert!(secret.len() >= 32, "{secret}");
    let sitekey = made["integration"]["sitekey"].as_str().unwrap().to_string();
    assert_eq!(made["integration"]["state"], "ok");
    let verify = |p: &Program, secret: &str, token: &str| {
        let body = json!({"secret": secret, "token": token, "action": "contact"});
        send(p.api, "POST", "/v1/verify", &[], &body.to_string())
    };
    let a = verify(&p, &secret, &solve(&p, &sitekey));
    assert_eq!(a.json()["success"], true, "{}", a.text);

    // never shown again, also not in the history or the database as it is
    for path in [
        "/admin/v1/integrations/shop",
        "/admin/v1/integrations",
        "/admin/v1/changes",
    ] {
        let a = p.admin("GET", path, Value::Null);
        assert!(!a.text.contains(&secret), "{path}");
    }
    let database = std::fs::read(e.path("torwache.db")).unwrap();
    let wal = std::fs::read(e.path("torwache.db-wal")).unwrap_or_default();
    let found = |data: &[u8]| data.windows(secret.len()).any(|w| w == secret.as_bytes());
    assert!(!found(&database) && !found(&wal));

    // a change shows none either
    let changed = create(&p, "shop", json!({"title": "Kasse"}));
    assert_eq!(changed["secret"], Value::Null);
    assert_eq!(changed["integration"]["title"], "Kasse");

    // it survives a restart
    p.stop();
    let p = Program::start(&e, "");
    let a = verify(&p, &secret, &solve(&p, &sitekey));
    assert_eq!(a.json()["success"], true, "{}", a.text);

    // renewed: the old one is no longer good
    let a = p.admin("POST", "/admin/v1/integrations/shop/secret", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    let renewed = a.json()["secret"].as_str().unwrap().to_string();
    assert_ne!(renewed, secret);
    let a = verify(&p, &secret, &solve(&p, &sitekey));
    assert_eq!(a.json()["success"], false, "{}", a.text);
    let a = verify(&p, &renewed, &solve(&p, &sitekey));
    assert_eq!(a.json()["success"], true, "{}", a.text);

    // an integration that takes its secret from a file switches to a stored one
    let a = p.admin("POST", "/admin/v1/integrations/contact/secret", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(a.json()["integration"]["secret_source"], "stored");
    let a = p.admin("POST", "/admin/v1/integrations/nope/secret", Value::Null);
    assert_eq!(a.status, 404);

    // with another signing key the stored one cannot be read: only that integration is out
    p.stop();
    e.write("key", &"z".repeat(32));
    let p = Program::start(&e, "");
    let a = p.admin("GET", "/admin/v1/integrations/shop", Value::Null);
    assert_eq!(a.json()["state"], "secret_missing", "{}", a.text);
}

#[test]
fn defaults_show_every_value_and_ip_lists_their_state() {
    let e = Env::new(CONFIG);
    let p = Program::start(&e, "");
    let a = p.admin("GET", "/admin/v1/defaults", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    let v = a.json();
    assert_eq!(v["defaults"]["pow"]["bits"], 10);
    assert_eq!(
        v["values"]["pow"]["bits"],
        json!({"value": 10, "from": "defaults"})
    );
    assert_eq!(
        v["values"]["min_age"]["mode"],
        json!({"value": "on", "from": "built_in"})
    );

    let a = p.admin("GET", "/admin/v1/ip-lists", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(a.json()["ip_lists"], json!([]));
    // nothing is loaded here, so there is nothing to fetch
    let a = p.admin("POST", "/admin/v1/ip-lists/refresh", Value::Null);
    assert_eq!(a.status, 400, "{}", a.text);
}

#[test]
fn the_tools_have_the_names_of_the_concept() {
    let e = Env::new(CONFIG);
    let p = Program::start(&e, "");
    let listed = mcp(
        &p,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .json();
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_integrations",
            "get_integration",
            "create_integration",
            "update_integration",
            "delete_integration",
            "rotate_integration_secret",
            "get_defaults",
            "update_defaults",
            "list_domains",
            "add_domain",
            "check_domain",
            "remove_domain",
            "get_embed_code",
            "get_stats",
            "get_rejections",
            "list_changes",
            "get_ip_lists",
            "refresh_ip_lists",
        ]
    );
    let settings = json!({"hosts": ["shop.example.org"]});
    let made = call(
        &p,
        "create_integration",
        json!({"name": "shop", "settings": settings}),
    );
    let made = made.unwrap();
    assert!(made["secret"].is_string(), "{made}");
    let again = call(
        &p,
        "create_integration",
        json!({"name": "shop", "settings": settings}),
    );
    assert!(again.is_err());
    let unknown = call(
        &p,
        "update_integration",
        json!({"name": "nope", "settings": {}}),
    );
    assert!(unknown.is_err());
    let renewed = call(&p, "rotate_integration_secret", json!({"name": "shop"})).unwrap();
    assert_ne!(renewed["secret"], made["secret"]);
    call(&p, "delete_integration", json!({"name": "shop"})).unwrap();
}

#[test]
fn the_page_is_served_and_the_api_is_not_hidden_by_it() {
    let e = Env::new(CONFIG);
    let p = Program::start(&e, "");
    let get = |path: &str| send(p.management.unwrap(), "GET", path, &[], "");
    for path in ["/", "/integrations/shop", "/setup?code=x"] {
        let a = get(path);
        assert_eq!(a.status, 200, "{path}: {}", a.text);
        assert!(a.header("content-type").unwrap().starts_with("text/html"));
        assert!(
            a.header("content-security-policy").is_some(),
            "{}",
            a.headers
        );
    }
    let a = get("/admin/v1/nothing");
    assert_eq!(a.status, 404, "{}", a.text);
    let a = get("/assets/../../Cargo.toml");
    assert!(!a.text.contains("[package]"));
}
