//! The state of an integration (`ok`, `weakened`, `restricted`, `off`, `secret_missing`) reads the same on every
//! path, and the MCP tools are exactly the ones that are listed.

mod common;

use common::program::*;
use common::*;
use serde_json::{Value, json};

fn env() -> Env {
    let e = Env::new(CONFIG);
    e.write("shop_secret", "secret-shop-0123456789abcdef");
    e.write("plain_secret", "secret-plain-0123456789abcdef");
    e
}

fn new_integration(e: &Env, secret: &str, host: &str) -> Value {
    json!({"hosts": [host], "secret_file": e.path(secret)})
}

#[test]
fn every_state_reads_the_same_in_healthz_get_integration_and_the_overview() {
    let e = env();
    // the missing secret wins over `active = off`
    let p = Program::start(&e, "");
    let a = p.admin(
        "PATCH",
        "/admin/v1/integrations/partner",
        json!({"active": "off"}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    p.stop();
    std::fs::remove_file(e.path("partner_secret")).unwrap();

    let p = Program::start(&e, "");
    let a = p.admin(
        "PATCH",
        "/admin/v1/integrations/contact",
        json!({"rate": {"mode": "off"}}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    for (name, secret, host, patch) in [
        (
            "shop",
            "shop_secret",
            "shop.example.org",
            json!({"active": "off"}),
        ),
        ("plain", "plain_secret", "plain.example.org", json!({})),
    ] {
        let mut body = new_integration(&e, secret, host);
        body.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        let a = p.admin("PATCH", &format!("/admin/v1/integrations/{name}"), body);
        assert_eq!(a.status, 200, "{}", a.text);
    }
    let expected = [
        ("contact", "weakened"),
        ("partner", "secret_missing"),
        ("shop", "off"),
        ("plain", "ok"),
    ];

    let health = send(p.api, "GET", "/healthz", &[], "").json();
    let overview = p.admin("GET", "/admin/v1/integrations", Value::Null).json();
    for (name, state) in expected {
        assert_eq!(health[name], state, "healthz {name}");
        let one = p
            .admin(
                "GET",
                &format!("/admin/v1/integrations/{name}"),
                Value::Null,
            )
            .json();
        assert_eq!(one["state"], state, "get_integration {name}");
        let listed = overview["integrations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == name)
            .unwrap();
        assert_eq!(listed["state"], state, "overview {name}");
    }
    // `problem` only where a secret is missing
    let one = p
        .admin("GET", "/admin/v1/integrations/partner", Value::Null)
        .json();
    assert!(one["problem"].as_str().unwrap().contains("partner_secret"));
    let one = p
        .admin("GET", "/admin/v1/integrations/contact", Value::Null)
        .json();
    assert_eq!(one.get("problem"), None);
    // healthz names nothing but the integrations while no IP list is loaded
    assert_eq!(health.as_object().unwrap().len(), expected.len());
}

fn mcp(p: &Program, message: Value) -> Reply {
    let bearer = format!("Bearer {ADMIN_TOKEN}");
    send(
        p.management.unwrap(),
        "POST",
        "/mcp",
        &[
            ("Authorization", &bearer),
            ("Accept", "application/json, text/event-stream"),
        ],
        &message.to_string(),
    )
}

#[test]
fn an_unknown_mcp_tool_is_an_error_and_every_listed_tool_is_known() {
    let e = env();
    let p = Program::start(&e, "");

    // also with arguments that the statistics would accept
    for given in [json!({}), json!({"integration": "contact"}), Value::Null] {
        let answer = mcp(
            &p,
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                   "params": {"name": "drop_everything", "arguments": given}}),
        )
        .json();
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
        assert_eq!(answer["error"]["message"], "there is no such tool");
        assert_eq!(answer["result"], Value::Null);
    }

    // each tool that is listed is also served: the answer is a result, never "no such tool"
    let listed = mcp(
        &p,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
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
    for name in names {
        let answer = mcp(
            &p,
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                   "params": {"name": name, "arguments": {}}}),
        )
        .json();
        assert_eq!(answer["error"], Value::Null, "{name}: {answer}");
        assert!(answer["result"]["content"][0]["text"].is_string(), "{name}");
    }
}

/// A wrong host or sitekey stored before it was checked does not stop the start (see
/// `database.rs`), but healthz and the overview must not say `ok` while visitors are turned away.
#[test]
fn a_wrong_stored_host_or_sitekey_reads_restricted_in_healthz_the_overview_and_mcp() {
    let e = env();
    let row = |sitekey: &str, hosts: Value, secret: &str| {
        let mut row = json!({"sitekey": sitekey, "secret_file": e.path(secret)});
        if !hosts.is_null() {
            row["hosts"] = hosts;
        }
        row
    };
    let stored = vec![
        (String::new(), json!({"hosts": ["*.example.org"]})),
        (
            "contact".into(),
            row("a b", json!(["https://www.example.org"]), "contact_secret"),
        ),
        (
            "inheriting".into(),
            row("sk_inherit_0003", Value::Null, "contact_secret"),
        ),
        (
            "partner".into(),
            row(
                "sk_partner_0002",
                json!(["partner.example.org"]),
                "partner_secret",
            ),
        ),
    ];
    drop(service::db::Db::open(&e.path("torwache.db"), 10, T, || Ok(stored)).unwrap());

    let p = Program::start(&e, "");
    let health = send(p.api, "GET", "/healthz", &[], "").json();
    let overview = p.admin("GET", "/admin/v1/integrations", Value::Null).json();
    let over_mcp = mcp(
        &p,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"name": "list_integrations", "arguments": {}}}),
    )
    .json()["result"]["structuredContent"]
        .clone();
    assert_eq!(overview, over_mcp, "API and MCP show the same overview");
    let find = |name: &str| {
        overview["integrations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == name)
            .unwrap()
            .clone()
    };
    for (name, state) in [
        ("contact", "restricted"),
        ("inheriting", "restricted"),
        ("partner", "ok"),
    ] {
        assert_eq!(health[name], state, "healthz {name}");
        assert_eq!(find(name)["state"], state, "overview {name}");
        let one = p
            .admin(
                "GET",
                &format!("/admin/v1/integrations/{name}"),
                Value::Null,
            )
            .json();
        assert_eq!(one, find(name), "get_integration {name}");
    }
    // plain text: which value, and how to fix it
    let problem = find("contact")["problem"].as_str().unwrap().to_string();
    for part in ["https://www.example.org", "a b", "ändern"] {
        assert!(problem.contains(part), "{part}: {problem}");
    }
    // German all the way, and the way to fix it names this integration
    for part in [
        "Die Einbindung „contact“ enthält",
        "ist kein Hostname",
        "darf nur Buchstaben",
        "PATCH /admin/v1/integrations/contact ",
    ] {
        assert!(problem.contains(part), "{part}: {problem}");
    }
    for english in ["is not a host name", "may only have", "<Name>"] {
        assert!(!problem.contains(english), "{english}: {problem}");
    }
    let problem = find("inheriting")["problem"].as_str().unwrap().to_string();
    for part in [
        "*.example.org",
        "Die Standardwerte enthalten",
        "PATCH /admin/v1/defaults ",
    ] {
        assert!(problem.contains(part), "{part}: {problem}");
    }
    assert_eq!(find("partner").get("problem"), None);

    // the repair clears it again
    let a = p.admin(
        "PATCH",
        "/admin/v1/integrations/contact",
        json!({"sitekey": "sk_contact_0001", "hosts": ["www.example.org"]}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let a = p.admin(
        "PATCH",
        "/admin/v1/defaults",
        json!({"hosts": ["www.example.org"]}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let health = send(p.api, "GET", "/healthz", &[], "").json();
    assert_eq!(health["contact"], "ok");
    assert_eq!(health["inheriting"], "ok");
}
