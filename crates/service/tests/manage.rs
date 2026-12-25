//! Stand-alone operation with the real program: its own database, integrations and statistics
//! over the management API and MCP.

mod common;

use common::program::*;
use common::*;
use serde_json::{Value, json};

const SECRET_SHOP: &str = "secret-shop-0123456789abcdef";
const ORIGIN_SHOP: &str = "https://shop.example.org";

fn config() -> String {
    CONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nmin_age = { seconds = 0.5 }",
    )
}

fn env() -> Env {
    let e = Env::new(&config());
    e.write("shop_secret", SECRET_SHOP);
    e
}

fn shop(e: &Env) -> Value {
    json!({"hosts": ["shop.example.org"], "secret_file": e.path("shop_secret")})
}

#[test]
fn an_operator_manages_integrations_and_statistics_and_both_survive_a_restart() {
    let e = env();
    let mut p = Program::start(&e, "");
    assert!(
        p.seen.iter().any(|l| l.contains("imported 2 integrations")),
        "{:?}",
        p.seen
    );
    // the first start takes the file over: nothing to warn about
    assert!(
        !p.seen.iter().any(|l| l.contains("not read")),
        "{:?}",
        p.seen
    );

    // only with the admin token
    let management = p.management.unwrap();
    for header in [None, Some("Bearer wrong-token-0123456789abcdef012")] {
        let headers: Vec<_> = header.map(|h| ("Authorization", h)).into_iter().collect();
        let a = send(management, "GET", "/admin/v1/integrations", &headers, "");
        assert_eq!(a.status, 401, "{header:?}");
    }
    // and only on its own address
    let a = send(p.api, "GET", "/admin/v1/integrations", &[], "");
    assert_eq!(a.status, 404);

    let list = p.admin("GET", "/admin/v1/integrations", Value::Null).json();
    let names: Vec<&str> = list["integrations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["contact", "partner"]);
    let contact = &list["integrations"][0];
    assert_eq!(contact["state"], "ok");
    assert_eq!(
        contact["values"]["pow"]["bits"],
        json!({"value": 10, "from": "defaults"})
    );
    assert_eq!(
        contact["values"]["rate"]["slow_at"],
        json!({"value": 128, "from": "built_in"})
    );
    assert_eq!(list["defaults"]["pow"]["bits"], 10);
    assert!(!list.to_string().contains(SECRET_CONTACT));

    // create: first a preview, which saves nothing
    let path = "/admin/v1/integrations/shop";
    let a = p.admin("PATCH", &format!("{path}?dry_run=true"), shop(&e));
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(a.json()["saved"], false);
    assert_eq!(p.admin("GET", path, Value::Null).status, 404);

    let a = p.admin("PATCH", path, shop(&e));
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(a.json()["saved"], true);
    let sitekey = a.json()["integration"]["sitekey"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(sitekey.starts_with("sk_shop_"), "{sitekey}");

    // the new integration protects its form at once
    let token = p.token_of(&sitekey, ORIGIN_SHOP);
    assert_eq!(p.verify_with(SECRET_SHOP, &token).json()["success"], true);

    // change and take back one field
    let bits = |p: &Program| p.ask(&sitekey, ORIGIN_SHOP, &[]).json()["bits"].clone();
    let a = p.admin("PATCH", path, json!({"pow": {"bits": 11}}));
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(bits(&p), 11);
    p.admin("PATCH", path, json!({"pow": {"bits": null}}));
    assert_eq!(bits(&p), 10);

    // a wrong value changes nothing and says why
    for (patch, clue) in [
        (json!({"pow": {"bits": 99}}), "pow.bits"),
        (json!({"secret_file": "/does/not/exist"}), "not readable"),
        // a device or pipe would never end
        (json!({"secret_file": "/dev/null"}), "not a file"),
        (json!({"colour": "red"}), "colour"),
        (json!({"hosts": null}), "hosts is missing"),
        (json!({"secret_file": null}), "secret_file is missing"),
        (json!({"sitekey": "sk_contact_0001"}), "used twice"),
        (json!({"ip_lists": {"tor": "raise"}}), "does not load"),
        (json!(["not", "an", "object"]), "object"),
    ] {
        let a = p.admin("PATCH", path, patch.clone());
        assert_eq!(a.status, 400, "{patch}: {}", a.text);
        let error = a.json()["error"].as_str().unwrap().to_string();
        assert!(error.contains(clue), "{patch}: {error}");
        assert_eq!(bits(&p), 10);
    }
    let a = p.admin("PATCH", "/admin/v1/integrations/-bad%20name", shop(&e));
    assert_eq!(a.status, 400, "{}", a.text);

    // defaults apply to every integration that says nothing else
    let a = p.admin("PATCH", "/admin/v1/defaults", json!({"pow": {"bits": 12}}));
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(bits(&p), 12);

    // switched off: no token needed, and healthz says so
    let a = p.admin("PATCH", path, json!({"active": "off"}));
    assert_eq!(a.json()["integration"]["state"], "off");
    assert_eq!(p.verify_with(SECRET_SHOP, "").json()["success"], true);
    let health = send(p.api, "GET", "/healthz", &[], "").json();
    assert_eq!(health["shop"], "off");

    let totals = p.totals("shop");
    assert_eq!(totals["solved"], 1);
    assert_eq!(totals["verification"], 1);
    assert_eq!(totals["ok"], 1);
    assert_eq!(totals["unchecked"], 1);
    let challenges = totals["challenge"].as_u64().unwrap();
    assert!(challenges >= 10, "{totals}");

    let daily = p
        .admin("GET", "/admin/v1/stats?resolution=day", Value::Null)
        .json();
    assert_eq!(daily["resolution"], "day");
    assert_eq!(daily["integrations"]["shop"]["active"], false);
    assert_eq!(daily["integrations"]["shop"]["totals"], totals);
    let series = daily["integrations"]["shop"]["series"].as_array().unwrap();
    assert_eq!(series[0]["time"].as_u64().unwrap() % 86_400_000, 0);
    assert!(!daily.to_string().contains("127.0.0.1"));

    // settings and numbers are in the database; the configuration file is not read again
    let spent = {
        let t = p.token();
        assert_eq!(p.verify(&t).json()["success"], true);
        t
    };
    p.stop();
    e.write_config("this is not read again");
    p = Program::start(&e, "");
    // a file that is still there is ignored, and the operator is told so on every start
    let warning = p.seen.iter().find(|l| l.contains("not read")).unwrap();
    assert!(warning.starts_with("warning: "), "{warning}");
    assert!(
        warning.contains(&e.path("torwache.toml").display().to_string()),
        "{warning}"
    );
    assert!(warning.contains("management API or MCP"), "{warning}");
    // the guide tells operators to leave the file untouched (a changed stack file breaks updates)
    assert!(!warning.contains("take the file out"), "{warning}");
    assert!(warning.contains("can stay"), "{warning}");
    assert_eq!(p.totals("shop"), totals);
    assert_eq!(p.verify(&spent).json()["reason"], "used");
    assert_eq!(bits(&p), 12);
    let again = p.admin("GET", path, Value::Null).json();
    assert_eq!(again["sitekey"], sitekey.as_str());
    assert_eq!(again["own"]["active"], "off");

    // delete: the form is unknown from now on, its numbers stay until they expire
    let a = p.admin("DELETE", path, Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(p.admin("GET", path, Value::Null).status, 404);
    assert_eq!(p.admin("DELETE", path, Value::Null).status, 404);
    assert_eq!(
        p.ask(&sitekey, ORIGIN_SHOP, &[]).json()["reason"],
        "bad_sitekey"
    );
    assert_eq!(p.totals("shop")["ok"], 1);
    let a = p.admin("GET", "/admin/v1/stats?integration=nosuch", Value::Null);
    assert_eq!(a.status, 404, "{}", a.text);
}

#[test]
fn an_agent_does_the_same_over_mcp() {
    let e = env();
    let p = Program::start(&e, "");

    let a = mcp(
        &p,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "test", "version": "1"}}}),
    )
    .json();
    assert_eq!(a["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(a["result"]["serverInfo"]["name"], "torwache");
    assert!(a["result"]["capabilities"]["tools"].is_object());
    let a = mcp(
        &p,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );
    assert_eq!((a.status, a.text.as_str()), (202, ""));

    let a = mcp(
        &p,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .json();
    let tools = a["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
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
    for tool in tools {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert!(tool["description"].as_str().unwrap().len() > 20, "{tool}");
    }

    // one core: what MCP changes, the API and the form see
    let preview = call(
        &p,
        "create_integration",
        json!({"name": "shop", "settings": shop(&e), "dry_run": true}),
    )
    .unwrap();
    assert_eq!(preview["saved"], false);
    let created = call(
        &p,
        "create_integration",
        json!({"name": "shop", "settings": shop(&e)}),
    )
    .unwrap();
    assert_eq!(created["saved"], true);
    let sitekey = created["integration"]["sitekey"].as_str().unwrap();
    assert_eq!(
        p.admin("GET", "/admin/v1/integrations/shop", Value::Null)
            .json(),
        call(&p, "get_integration", json!({"name": "shop"})).unwrap()
    );
    let token = p.token_of(sitekey, ORIGIN_SHOP);
    assert_eq!(p.verify_with(SECRET_SHOP, &token).json()["success"], true);

    call(
        &p,
        "update_defaults",
        json!({"settings": {"pow": {"bits": 11}}}),
    )
    .unwrap();
    let all = call(&p, "list_integrations", json!({})).unwrap();
    assert_eq!(all["integrations"].as_array().unwrap().len(), 3);
    assert_eq!(all["defaults"]["pow"]["bits"], 11);

    let numbers = call(&p, "get_stats", json!({"integration": "shop"})).unwrap();
    assert_eq!(numbers["integrations"]["shop"]["totals"]["ok"], 1);

    let error = call(
        &p,
        "update_integration",
        json!({"name": "shop", "settings": {"pow": {"bits": 99}}}),
    )
    .unwrap_err();
    assert!(error.contains("pow.bits"), "{error}");
    // no name must not reach the defaults
    let nameless = json!({"name": "", "settings": {"pow": {"bits": 22}}});
    let error = call(&p, "update_integration", nameless).unwrap_err();
    assert!(error.contains("name"), "{error}");
    let all = call(&p, "list_integrations", json!({})).unwrap();
    assert_eq!(all["defaults"]["pow"]["bits"], 11);
    assert!(call(&p, "get_integration", json!({})).is_err());
    call(&p, "delete_integration", json!({"name": "shop"})).unwrap();
    assert!(call(&p, "get_integration", json!({"name": "shop"})).is_err());

    // the names of before keep working (not listed): one way to create or change, and the others
    let old = json!({"name": "shop", "settings": shop(&e)});
    assert_eq!(
        call(&p, "set_integration", old.clone()).unwrap()["saved"],
        true
    );
    assert_eq!(call(&p, "set_integration", old).unwrap()["saved"], true);
    let settings = json!({"settings": {"pow": {"bits": 11}}});
    assert_eq!(call(&p, "set_defaults", settings).unwrap()["saved"], true);
    let numbers = call(&p, "get_statistics", json!({"integration": "shop"})).unwrap();
    assert!(numbers["integrations"]["shop"].is_object(), "{numbers}");
    call(&p, "remove_integration", json!({"name": "shop"})).unwrap();
    assert!(call(&p, "get_integration", json!({"name": "shop"})).is_err());

    // protocol errors
    for (message, code) in [
        (
            json!({"jsonrpc": "2.0", "id": 3, "method": "resources/list"}),
            -32601,
        ),
        (
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
                   "params": {"name": "drop_everything"}}),
            -32602,
        ),
        (json!([1, 2]), -32600),
    ] {
        assert_eq!(
            mcp(&p, message.clone()).json()["error"]["code"],
            code,
            "{message}"
        );
    }
    let ping = mcp(&p, json!({"jsonrpc": "2.0", "id": 5, "method": "ping"})).json();
    assert_eq!(ping["result"], json!({}));

    let management = p.management.unwrap();
    let bearer = format!("Bearer {ADMIN_TOKEN}");
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    assert_eq!(send(management, "POST", "/mcp", &[], body).status, 401);
    let from_a_web_page = [
        ("Authorization", bearer.as_str()),
        ("Origin", "https://example.com"),
    ];
    let a = send(management, "POST", "/mcp", &from_a_web_page, body);
    assert_eq!(a.status, 403);
}

#[test]
fn without_an_admin_token_the_management_is_off() {
    let e = Env::new(&config());
    std::fs::remove_file(e.path("admin_token")).unwrap();
    let mut p = Program::start(&e, "");
    assert_eq!(p.management, None);
    assert!(
        p.seen
            .iter()
            .any(|l| l.contains("management API and MCP are off")),
        "{:?}",
        p.seen
    );
    assert_eq!(p.verify(&p.token()).json()["success"], true);
    p.child.kill().unwrap();
    p.wait_for_exit();

    e.write("admin_token", "too short");
    let out = command(&e).output().unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(error.contains("32 characters"), "{error}");
}

#[test]
fn a_broken_import_stops_the_start_and_is_tried_again() {
    let e = env();
    e.write_config("[defaults]\npow = { bits = 99 }\n");
    let out = command(&e).output().unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(error.contains("pow.bits"), "{error}");

    e.write_config(&config());
    let p = Program::start(&e, "");
    assert_eq!(p.challenge(None).status, 200);
}

#[test]
fn an_empty_start_without_a_file_is_filled_over_the_api() {
    let e = env();
    std::fs::remove_file(e.path("torwache.toml")).unwrap();
    let p = Program::start(&e, "");
    let list = p.admin("GET", "/admin/v1/integrations", Value::Null).json();
    assert_eq!(list["integrations"], json!([]));
    let mut new = shop(&e);
    new["sitekey"] = "sk_first_form".into();
    let a = p.admin("PATCH", "/admin/v1/integrations/shop", new);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(p.ask("sk_first_form", ORIGIN_SHOP, &[]).status, 200);
}

#[test]
fn a_missing_secret_does_not_lock_the_operator_out() {
    let e = env();
    Program::start(&e, "").stop();
    std::fs::remove_file(e.path("partner_secret")).unwrap();
    let mut p = Program::start(&e, "");
    p.seen.iter().find(|l| l.contains("partner")).unwrap();
    let partner = "/admin/v1/integrations/partner";
    let a = p.admin("GET", partner, Value::Null).json();
    assert_eq!(a["state"], "secret_missing");
    assert!(a["problem"].as_str().unwrap().contains("partner_secret"));
    // the other form keeps working, and the broken one can be removed
    assert_eq!(p.verify(&p.token()).json()["success"], true);
    let a = p.verify_with(SECRET_PARTNER, "a.b");
    assert_eq!(a.json()["success"], false);
    assert_eq!(p.admin("DELETE", partner, Value::Null).status, 200);
    p.child.kill().unwrap();
}

#[test]
fn the_preview_of_a_new_integration_shows_the_sitekey_that_is_saved() {
    let e = env();
    let p = Program::start(&e, "");
    let path = "/admin/v1/integrations/shop";
    let sitekey = |a: &Reply| {
        a.json()["integration"]["sitekey"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let preview = p.admin("PATCH", &format!("{path}?dry_run=true"), shop(&e));
    assert_eq!(preview.status, 200, "{}", preview.text);
    assert_eq!(preview.json()["saved"], false);
    let saved = p.admin("PATCH", path, shop(&e));
    assert_eq!(saved.json()["saved"], true);
    assert_eq!(sitekey(&preview), sitekey(&saved));
    assert!(sitekey(&saved).starts_with("sk_shop_"));

    // the same over MCP, for a second integration
    let arguments =
        |dry_run: bool| json!({"name": "blog", "settings": shop(&e), "dry_run": dry_run});
    let preview = call(&p, "create_integration", arguments(true)).unwrap();
    let saved = call(&p, "create_integration", arguments(false)).unwrap();
    assert_eq!(
        preview["integration"]["sitekey"],
        saved["integration"]["sitekey"]
    );
    assert_ne!(saved["integration"]["sitekey"], sitekey_of(&p, "shop"));
}

fn sitekey_of(p: &Program, name: &str) -> Value {
    p.admin(
        "GET",
        &format!("/admin/v1/integrations/{name}"),
        Value::Null,
    )
    .json()["sitekey"]
        .clone()
}

#[test]
fn a_list_that_is_not_loaded_is_not_said_to_come_from_the_defaults() {
    let e = env();
    let p = Program::start(&e, "");
    let a = p
        .admin("GET", "/admin/v1/integrations/contact", Value::Null)
        .json();
    let tor = &a["values"]["ip_lists"]["tor"];
    assert_eq!(tor["loaded"], false);
    assert_eq!(tor["mode"]["value"], "off");
    assert_eq!(tor["mode"]["from"], "built_in", "{tor}");
}

#[test]
fn a_wrong_host_or_sitekey_is_refused_and_a_plain_host_name_works() {
    let e = env();
    let p = Program::start(&e, "");
    let path = "/admin/v1/integrations/shop";
    let secret = e.path("shop_secret");
    for (patch, clue) in [
        (
            json!({"hosts": ["https://shop.example.org"]}),
            "https://shop.example.org",
        ),
        (
            json!({"hosts": ["shop.example.org:8443"]}),
            "shop.example.org:8443",
        ),
        (json!({"hosts": ["*.example.org"]}), "*.example.org"),
        (json!({"sitekey": "a b\n"}), "sitekey"),
    ] {
        let mut body = json!({"hosts": ["shop.example.org"], "secret_file": secret});
        body.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        let a = p.admin("PATCH", path, body);
        assert_eq!(a.status, 400, "{patch}: {}", a.text);
        let error = a.json()["error"].as_str().unwrap().to_string();
        assert!(error.contains(clue), "{patch}: {error}");
        // the operator saved over the API and knows no file: no TOML notation
        assert!(error.starts_with("integration \"shop\": "), "{error}");
        assert!(!error.contains("[integration"), "{error}");
        assert!(
            error.contains("www.example.org") || error.contains("sk_example-1"),
            "{error}"
        );
        // nothing was saved
        assert_eq!(p.admin("GET", path, Value::Null).status, 404, "{patch}");
    }

    // a plain host name still works, also written in capitals, and a browser from there is served
    let body = json!({"hosts": ["Shop.Example.org"], "secret_file": secret});
    let a = p.admin("PATCH", path, body);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(
        a.json()["integration"]["values"]["hosts"]["value"],
        json!(["shop.example.org"])
    );
    let sitekey = a.json()["integration"]["sitekey"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(p.ask(&sitekey, ORIGIN_SHOP, &[]).status, 200);
    // what is stored is lower case too, not only what is in effect
    let stored = p.admin("GET", path, Value::Null).json();
    assert_eq!(stored["own"]["hosts"], json!(["shop.example.org"]));

    // a bad value in an existing integration changes nothing either
    let a = p.admin(
        "PATCH",
        path,
        json!({"hosts": ["https://shop.example.org"]}),
    );
    assert_eq!(a.status, 400, "{}", a.text);
    assert_eq!(p.ask(&sitekey, ORIGIN_SHOP, &[]).status, 200);
}

#[test]
fn hosts_from_the_start_file_are_stored_in_lower_case_too() {
    let e = env();
    e.write_config(&config().replace("\"www.example.org\"", "\"WWW.Example.org\""));
    let p = Program::start(&e, "");
    let stored = p
        .admin("GET", "/admin/v1/integrations/contact", Value::Null)
        .json();
    assert_eq!(stored["own"]["hosts"], json!(["www.example.org"]));
    assert_eq!(
        stored["values"]["hosts"]["value"],
        json!(["www.example.org"])
    );
    assert_eq!(p.challenge(None).status, 200);

    // and in the defaults
    let a = p.admin(
        "PATCH",
        "/admin/v1/defaults",
        json!({"hosts": ["Defaults.Example.org"]}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(
        a.json()["defaults"]["hosts"],
        json!(["defaults.example.org"])
    );
}

#[test]
fn a_misspelt_preview_or_any_parameter_on_delete_is_refused_and_changes_nothing() {
    let e = env();
    let p = Program::start(&e, "");
    let path = "/admin/v1/integrations/shop";
    let a = p.admin("PATCH", path, shop(&e));
    assert_eq!(a.status, 200, "{}", a.text);
    let before = p.admin("GET", path, Value::Null).json();

    for (method, query) in [
        ("DELETE", "dry_run=true"),
        ("DELETE", "dry_run=false"),
        ("DELETE", "force=1"),
        ("PATCH", "dryrun=true"),
        ("PATCH", "dry-run=true"),
        ("PATCH", "preview=true"),
    ] {
        let a = p.admin(method, &format!("{path}?{query}"), json!({"active": "off"}));
        assert_eq!(a.status, 400, "{method} {query}: {}", a.text);
        assert!(a.json()["error"].is_string(), "{}", a.text);
        let now = p.admin("GET", path, Value::Null).json();
        assert_eq!(now, before, "{method} {query}");
    }

    let a = p.admin(
        "PATCH",
        "/admin/v1/defaults?dryrun=true",
        json!({"pow": {"bits": 12}}),
    );
    assert_eq!(a.status, 400, "{}", a.text);
    assert_eq!(p.admin("GET", path, Value::Null).json(), before);
}

#[test]
fn every_change_is_kept_with_who_when_and_what() {
    let e = env();
    let p = Program::start(&e, "");
    let changes = |p: &Program, query: &str| {
        let a = p.admin("GET", &format!("/admin/v1/changes{query}"), Value::Null);
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()["changes"].as_array().unwrap().clone()
    };

    // the file taken over at the first start is the first entry per section
    let first = changes(&p, "");
    assert_eq!(first.len(), 3, "{first:?}");
    assert!(first.iter().all(|c| c["actor"] == "import"), "{first:?}");
    assert!(first.iter().all(|c| c["action"] == "create"), "{first:?}");
    assert!(first.iter().any(|c| c["integration"].is_null()));

    // a preview leaves nothing behind
    p.admin(
        "PATCH",
        "/admin/v1/integrations/shop?dry_run=true",
        shop(&e),
    );
    assert_eq!(changes(&p, "").len(), 3);

    p.admin("PATCH", "/admin/v1/integrations/shop", shop(&e));
    let a = p.admin(
        "PATCH",
        "/admin/v1/integrations/contact",
        json!({"rate": {"slow_at": 50}}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    // a rejected change leaves nothing behind either
    p.admin(
        "PATCH",
        "/admin/v1/integrations/contact",
        json!({"pow": {"bits": 99}}),
    );
    call(
        &p,
        "update_integration",
        json!({"name": "contact", "settings": {"rate": {"slow_at": null}}}),
    )
    .unwrap();
    p.admin("PATCH", "/admin/v1/defaults", json!({"pow": {"bits": 11}}));
    p.admin("DELETE", "/admin/v1/integrations/shop", Value::Null);

    let all = changes(&p, "");
    let story: Vec<(String, String, String)> = all
        .iter()
        .take(5)
        .map(|c| {
            let integration = c["integration"].as_str().unwrap_or("-");
            let text = |key: &str| c[key].as_str().unwrap().to_string();
            (text("action"), integration.into(), text("via"))
        })
        .collect();
    let line = |a: &str, i: &str, v: &str| (a.to_string(), i.to_string(), v.to_string());
    assert_eq!(
        story,
        [
            line("remove", "shop", "api"),
            line("change", "-", "api"),
            line("change", "contact", "mcp"),
            line("change", "contact", "api"),
            line("create", "shop", "api"),
        ]
    );
    assert!(all[..5].iter().all(|c| c["actor"] == "admin token"));
    // newest first, with ids that only grow and a time in milliseconds
    let ids: Vec<u64> = all.iter().map(|c| c["id"].as_u64().unwrap()).collect();
    assert!(ids.windows(2).all(|w| w[0] > w[1]), "{ids:?}");
    assert!(all[0]["time"].as_u64().unwrap() > 1_700_000_000_000);

    // what changed, field by field; `null` is "inherited"
    assert_eq!(
        all[3]["fields"],
        json!([{"path": "rate.slow_at", "from": null, "to": 50}])
    );
    assert_eq!(
        all[2]["fields"],
        json!([{"path": "rate.slow_at", "from": 50, "to": null}])
    );
    assert_eq!(
        all[1]["fields"],
        json!([{"path": "pow.bits", "from": 10, "to": 11}])
    );
    // a removal keeps what was there, for whoever has to put it back
    assert!(
        all[0]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "hosts" && f["to"].is_null())
    );

    // by integration and by number
    let only = changes(&p, "?integration=contact");
    assert_eq!(only.len(), 3, "import and two changes");
    assert_eq!(changes(&p, "?limit=2").len(), 2);
    let a = p.admin("GET", "/admin/v1/changes?limit=0", Value::Null);
    assert_eq!(a.status, 400, "{}", a.text);
    let a = p.admin("GET", "/admin/v1/changes?integration=nosuch", Value::Null);
    assert_eq!(a.json()["changes"], json!([]));

    // an agent reads the same list
    let by_agent = call(&p, "list_changes", json!({"integration": "contact"})).unwrap();
    assert_eq!(by_agent["changes"], json!(only));
    assert!(call(&p, "list_changes", json!({"limit": 0})).is_err());

    // no secret and no address ever lands in it
    let text = json!(all).to_string();
    assert!(!text.contains(SECRET_SHOP) && !text.contains(SECRET_CONTACT));
    assert!(!text.contains("127.0.0.1"));

    // it is in the database, so it survives a restart
    p.stop();
    let p = Program::start(&e, "");
    assert_eq!(changes(&p, ""), all);
}

#[test]
fn the_defaults_can_be_read_by_api_and_mcp_and_say_whom_they_concern() {
    let e = env();
    let p = Program::start(&e, "");
    let a = p.admin("GET", "/admin/v1/defaults", Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    let read = a.json();
    assert_eq!(read["defaults"]["pow"]["bits"], 10, "{read}");
    // every integration with the value that applies to it and where it comes from
    let names: Vec<&str> = read["integrations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"contact") && names.contains(&"partner"),
        "{read}"
    );
    assert_eq!(call(&p, "get_defaults", json!({})).unwrap(), read);

    // reading changes nothing
    assert_eq!(
        p.admin("GET", "/admin/v1/changes", Value::Null).json()["changes"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn switching_off_the_done_message_reaches_the_widget_at_once() {
    let e = env();
    let p = Program::start(&e, "");
    let task = |p: &Program| {
        let body = json!({"sitekey": "sk_contact_0001", "action": "contact"}).to_string();
        let headers = [("Origin", "https://www.example.org")];
        send(p.api, "POST", "/v1/challenge", &headers, &body).json()
    };
    // on: the answer stays as it always was
    assert_eq!(task(&p).get("done_message"), None);

    let patch = json!({"done_message": "off"});
    let a = p.admin("PATCH", "/admin/v1/defaults", patch);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(task(&p)["done_message"], false);

    let path = "/admin/v1/integrations/contact";
    let a = p.admin("PATCH", path, json!({"done_message": "on"})).json();
    let shown = &a["integration"]["values"]["done_message"];
    assert_eq!(*shown, json!({"value": "on", "from": "integration"}), "{a}");
    assert_eq!(task(&p).get("done_message"), None);
}

#[test]
fn the_documented_embed_code_leaves_the_done_message_to_the_setting() {
    // what a form says wins over the setting: a fixed "visible" would make `done_message` useless
    let readme = include_str!("../../../README.md");
    let blocks: Vec<&str> = readme.split("```").skip(1).step_by(2).collect();
    assert!(blocks.iter().any(|b| b.contains("cf-turnstile")));
    for block in blocks {
        assert!(!block.contains(r#"data-status="visible""#), "{block}");
    }
}
