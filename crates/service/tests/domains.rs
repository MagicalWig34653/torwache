//! External domains with the real program: an operator enters a domain, is told which DNS records
//! are needed, starts the check and sees in plain words whether it is active. The name server is
//! a simulated one on loopback.

mod common;

use common::dns::{FakeDns, Fault};
use common::program::*;
use common::*;
use serde_json::{Value, json};

const DOMAIN: &str = "check.kunde.example";
const HOST: &str = "torwache.example.org";
const V4: &str = "203.0.113.10";
const V6: &str = "2001:db8::10";

fn env_of(dns: &FakeDns) -> Vec<(&'static str, String)> {
    vec![
        ("TORWACHE_DNS_SERVER", dns.address.to_string()),
        ("TORWACHE_PUBLIC_HOST", HOST.into()),
        ("TORWACHE_PUBLIC_IPS", format!("{V4},{V6}")),
    ]
}

fn start(e: &Env, dns: &FakeDns) -> Program {
    let env = env_of(dns);
    let borrowed: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    Program::start_with(e, "", &borrowed)
}

fn via(p: &Program, host: &str, path: &str) -> Reply {
    send(p.api, "GET", path, &[("Host", host)], "")
}

fn mcp(p: &Program, tool: &str, arguments: Value) -> Result<Value, String> {
    let bearer = format!("Bearer {ADMIN_TOKEN}");
    let message = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
                         "params": {"name": tool, "arguments": arguments}});
    let a = send(
        p.management.unwrap(),
        "POST",
        "/mcp",
        &[("Authorization", &bearer), ("Accept", "application/json")],
        &message.to_string(),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let result = a.json()["result"].clone();
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    if result["isError"] == true {
        return Err(text);
    }
    Ok(result["structuredContent"].clone())
}

#[test]
fn an_operator_enters_a_domain_checks_the_dns_and_only_then_it_is_served() {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[V4], &[V6]);
    let e = Env::new(CONFIG);
    let p = start(&e, &dns);
    let path = format!("/admin/v1/domains/{DOMAIN}");

    // nothing entered: the service answers under any host name, as before
    assert_eq!(
        via(&p, "anything.example", "/turnstile/v0/api.js").status,
        200
    );

    // entering shows what to set up, and the domain is not active yet
    let a = p.admin("PUT", &path, Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    let domain = a.json();
    assert_eq!(domain["name"], DOMAIN);
    assert_eq!(domain["state"], "pending");
    assert_eq!(domain["active"], false);
    assert!(
        domain["status_text"]
            .as_str()
            .unwrap()
            .contains("noch nicht geprüft")
    );
    let records = domain["dns_records"].as_array().unwrap();
    assert_eq!(
        records[0],
        json!({"type": "CNAME", "name": DOMAIN, "value": HOST})
    );
    assert!(records.iter().any(|r| r["type"] == "A" && r["value"] == V4));
    assert!(
        records
            .iter()
            .any(|r| r["type"] == "AAAA" && r["value"] == V6)
    );

    // a pending domain is not served, and neither is any other name: only entered ones
    for host in [DOMAIN, "other.example"] {
        let a = via(&p, host, "/turnstile/v0/api.js");
        assert_eq!(a.status, 421, "{host}: {}", a.text);
    }
    // the server's own calls and the health check do not depend on the host name
    assert_eq!(via(&p, "torwache:8080", "/healthz").status, 200);

    // the DNS does not exist yet
    let a = p.admin("POST", &format!("{path}/check"), Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    let domain = a.json();
    assert_eq!(domain["state"], "failed");
    assert_eq!(domain["active"], false);
    assert!(
        domain["status_text"]
            .as_str()
            .unwrap()
            .contains("noch kein")
    );

    // a different IPv6 is named, the domain stays inactive
    dns.addresses("edge.cdn.example", &[V4], &["2001:db8::99"]);
    dns.cname(DOMAIN, "edge.cdn.example");
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "failed");
    let problems = a["problems"].as_array().unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.as_str().unwrap().contains("2001:db8::99"))
    );
    assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 421);

    // fixed: a chain of two CNAMEs ends at the server
    dns.cname("edge.cdn.example", HOST);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "active", "{a}");
    assert_eq!(a["active"], true);
    assert_eq!(a["cname_chain"], json!([DOMAIN, "edge.cdn.example", HOST]));
    assert!(a["status_text"].as_str().unwrap().contains("Aktiv:"));

    // now it is served, others still not (host names are not case sensitive, a port is ignored)
    assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 200);
    assert_eq!(
        via(&p, "Check.Kunde.Example:443", "/turnstile/v0/api.js").status,
        200
    );
    assert_eq!(via(&p, "other.example", "/turnstile/v0/api.js").status, 421);
    let a = send(
        p.api,
        "POST",
        "/v1/challenge",
        &[("Host", "other.example"), ("Origin", ORIGIN_CONTACT)],
        &json!({"sitekey": "sk_contact_0001", "action": "contact"}).to_string(),
    );
    assert_eq!(a.status, 421);
    let a = send(
        p.api,
        "POST",
        "/v1/challenge",
        &[("Host", DOMAIN), ("Origin", ORIGIN_CONTACT)],
        &json!({"sitekey": "sk_contact_0001", "action": "contact"}).to_string(),
    );
    assert_eq!(a.status, 200, "{}", a.text);

    // the embed code uses the chosen domain
    let a = p.admin(
        "GET",
        &format!("/admin/v1/integrations/contact/embed?domain={DOMAIN}"),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let html = a.json()["html"].as_str().unwrap().to_string();
    assert!(
        html.contains(&format!("https://{DOMAIN}/turnstile/v0/api.js")),
        "{html}"
    );
    assert!(html.contains("data-sitekey=\"sk_contact_0001\""), "{html}");

    // it survives a restart, and the list shows it
    let list = p.admin("GET", "/admin/v1/domains", Value::Null).json();
    assert_eq!(list["domains"][0]["name"], DOMAIN);
    assert_eq!(list["domains"][0]["state"], "active");
    assert_eq!(list["server"]["public_host"], HOST);
    p.stop();
    let p = start(&e, &dns);
    assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 200);
    assert_eq!(via(&p, "other.example", "/turnstile/v0/api.js").status, 421);

    // removing the last domain returns to the old behaviour
    assert_eq!(p.admin("DELETE", &path, Value::Null).status, 200);
    assert_eq!(p.admin("GET", &path, Value::Null).status, 404);
    assert_eq!(via(&p, "other.example", "/turnstile/v0/api.js").status, 200);
}

#[test]
fn a_domain_that_stops_pointing_at_the_server_is_switched_off_by_the_next_check() {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[V4], &[V6]);
    dns.cname(DOMAIN, HOST);
    let e = Env::new(CONFIG);
    let p = start(&e, &dns);
    let path = format!("/admin/v1/domains/{DOMAIN}");
    p.admin("PUT", &path, Value::Null);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "active", "{a}");

    dns.addresses(DOMAIN, &["198.51.100.7"], &[]);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "failed");
    assert_eq!(a["active"], false);
    assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 421);
}

#[test]
fn the_embed_api_and_mcp_share_the_public_address_and_domain_choices() {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[V4], &[V6]);
    let e = Env::new(CONFIG);
    let env = env_of(&dns);
    let mut borrowed: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    borrowed.push((
        "TORWACHE_PUBLIC_URL",
        "https://torwache.example.org/protection/@forms/",
    ));
    let p = Program::start_with(&e, "", &borrowed);
    let path = "/admin/v1/integrations/contact/embed";
    let second = "pruefung.example.org";
    let check_code = |domain: Option<&str>, base: &str| {
        let query = domain.map_or_else(String::new, |name| format!("?domain={name}"));
        let a = p.admin("GET", &format!("{path}{query}"), Value::Null);
        assert_eq!(a.status, 200, "{}", a.text);
        let mut args = json!({"integration": "contact"});
        if let Some(name) = domain {
            args["domain"] = name.into();
        }
        let embed = a.json();
        assert_eq!(mcp(&p, "get_embed_code", args).unwrap(), embed);
        assert_eq!(embed["script_url"], format!("{base}/turnstile/v0/api.js"));
        assert_eq!(
            embed["verify_url"],
            format!("{base}/turnstile/v0/siteverify")
        );
        assert!(
            embed["html"]
                .as_str()
                .unwrap()
                .contains(embed["script_url"].as_str().unwrap())
        );
        embed
    };

    check_code(None, "https://torwache.example.org/protection/@forms");
    for domain in [DOMAIN, second] {
        dns.cname(domain, HOST);
        mcp(&p, "add_domain", json!({"name": domain})).unwrap();
        assert_eq!(
            mcp(&p, "check_domain", json!({"name": domain})).unwrap()["active"],
            true
        );
        let embed = check_code(Some(domain), &format!("https://{domain}"));
        if domain == DOMAIN {
            assert_eq!(check_code(None, &format!("https://{domain}")), embed);
        }
    }
    let a = p.admin("GET", path, Value::Null);
    assert_eq!(a.status, 400, "{}", a.text);
    assert_eq!(a.json()["domains"], json!([DOMAIN, second]));
    assert_eq!(
        mcp(&p, "get_embed_code", json!({"integration": "contact"})).unwrap_err(),
        a.json()["error"].as_str().unwrap(),
    );
    assert_eq!(
        p.admin(
            "GET",
            &format!("{path}?domain=missing.example.org"),
            Value::Null
        )
        .status,
        404
    );
}

#[test]
fn the_embed_code_needs_an_active_domain_and_a_wrong_name_is_refused() {
    let dns = FakeDns::start();
    let e = Env::new(CONFIG);
    let p = start(&e, &dns);
    let placeholder = p.admin("GET", "/admin/v1/integrations/contact/embed", Value::Null);
    assert_eq!(placeholder.status, 200);
    assert_eq!(placeholder.json()["placeholder"], true);
    assert_eq!(
        placeholder.json()["script_url"],
        "https://ADRESSE-DEINER-TORWACHE/turnstile/v0/api.js"
    );
    for bad in [
        "https://check.kunde.example",
        "kunde example",
        "check.kunde.example:8080",
    ] {
        let a = p.admin(
            "PUT",
            &format!("/admin/v1/domains/{}", bad.replace(' ', "%20")),
            Value::Null,
        );
        assert!(
            a.status == 400 || a.status == 404,
            "{bad}: {} {}",
            a.status,
            a.text
        );
    }
    p.admin("PUT", &format!("/admin/v1/domains/{DOMAIN}"), Value::Null);
    assert_eq!(
        p.admin("GET", "/admin/v1/integrations/contact/embed", Value::Null)
            .status,
        400
    );
    let a = p.admin(
        "GET",
        &format!("/admin/v1/integrations/contact/embed?domain={DOMAIN}"),
        Value::Null,
    );
    assert_eq!(a.status, 400);
    assert!(
        a.json()["error"]
            .as_str()
            .unwrap()
            .contains("noch nicht aktiv"),
        "{}",
        a.text
    );
}

#[test]
fn the_same_flow_works_over_mcp() {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[V4], &[V6]);
    dns.addresses(DOMAIN, &[V4], &["2001:db8::99"]);
    let e = Env::new(CONFIG);
    let p = start(&e, &dns);

    let added = mcp(&p, "add_domain", json!({"name": DOMAIN})).unwrap();
    assert_eq!(added["state"], "pending");
    assert!(added["dns_records"].as_array().unwrap().len() >= 3);

    let failed = mcp(&p, "check_domain", json!({"name": DOMAIN})).unwrap();
    assert_eq!(failed["state"], "failed");
    assert!(
        failed["status_text"]
            .as_str()
            .unwrap()
            .contains("2001:db8::99")
    );
    let embed = mcp(
        &p,
        "get_embed_code",
        json!({"integration": "contact", "domain": DOMAIN}),
    );
    assert!(embed.unwrap_err().contains("noch nicht aktiv"));

    dns.addresses(DOMAIN, &[V4], &[V6]);
    let ok = mcp(&p, "check_domain", json!({"name": DOMAIN})).unwrap();
    assert_eq!(ok["state"], "active");
    let list = mcp(&p, "list_domains", json!({})).unwrap();
    assert_eq!(list["domains"][0]["active"], true);
    let embed = mcp(
        &p,
        "get_embed_code",
        json!({"integration": "contact", "domain": DOMAIN}),
    )
    .unwrap();
    assert!(embed["html"].as_str().unwrap().contains(DOMAIN));
    // one active domain is enough: it is taken without naming it
    let embed = mcp(&p, "get_embed_code", json!({"integration": "contact"})).unwrap();
    assert!(embed["html"].as_str().unwrap().contains(DOMAIN));

    mcp(&p, "remove_domain", json!({"name": DOMAIN})).unwrap();
    assert!(mcp(&p, "check_domain", json!({"name": DOMAIN})).is_err());
}

#[test]
fn without_a_public_address_a_check_says_so_in_plain_words() {
    let dns = FakeDns::start();
    let e = Env::new(CONFIG);
    let p = Program::start_with(&e, "", &[("TORWACHE_DNS_SERVER", &dns.address.to_string())]);
    p.admin("PUT", &format!("/admin/v1/domains/{DOMAIN}"), Value::Null);
    let a = p
        .admin(
            "POST",
            &format!("/admin/v1/domains/{DOMAIN}/check"),
            Value::Null,
        )
        .json();
    assert_eq!(a["state"], "failed");
    assert!(
        a["status_text"]
            .as_str()
            .unwrap()
            .contains("öffentliche Adresse")
    );
}

#[test]
fn the_old_address_stays_served_a_dns_outage_keeps_an_active_domain_and_a_cname_to_nowhere_is_named()
 {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[V4], &[V6]);
    dns.cname(DOMAIN, HOST);
    let e = Env::new(CONFIG);
    let p = start(&e, &dns);
    let path = format!("/admin/v1/domains/{DOMAIN}");

    // entering the first domain says what it does to the other addresses, and the server's own
    // name keeps working
    let a = p.admin("PUT", &path, Value::Null).json();
    let notice = a["notice"].as_str().unwrap();
    assert!(
        notice.contains("nur noch") && notice.contains(HOST),
        "{notice}"
    );
    assert_eq!(via(&p, HOST, "/turnstile/v0/api.js").status, 200);
    assert_eq!(via(&p, "old.example", "/turnstile/v0/api.js").status, 421);

    // a CNAME to a name that does not exist: the resolver says NXDOMAIN with the CNAME
    dns.cname(DOMAIN, "typo.example.org");
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    let said = a["status_text"].as_str().unwrap();
    assert!(
        said.contains("typo.example.org") && !said.contains("noch keinen"),
        "{said}"
    );

    dns.cname(DOMAIN, HOST);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "active", "{a}");

    // the name server stops answering: the domain stays active, and the answer says why the
    // check could not finish
    dns.mute(true);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "active", "{a}");
    assert_eq!(a["active"], true);
    let said = a["status_text"].as_str().unwrap();
    assert!(
        said.contains("nicht abschließen") && said.contains("erreichbar"),
        "{said}"
    );
    assert!(!said.contains("name server"), "{said}");
    assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 200);

    // a domain that was never active stays inactive after such a check
    dns.mute(false);
    p.admin("PUT", "/admin/v1/domains/neu.kunde.example", Value::Null);
    dns.mute(true);
    let a = p
        .admin(
            "POST",
            "/admin/v1/domains/neu.kunde.example/check",
            Value::Null,
        )
        .json();
    assert_eq!(a["state"], "failed");
}

#[test]
fn with_only_the_server_name_set_a_dns_outage_keeps_an_active_domain_and_says_what_failed() {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[V4], &[V6]);
    dns.cname(DOMAIN, HOST);
    let e = Env::new(CONFIG);
    let server = dns.address.to_string();
    let p = Program::start_with(
        &e,
        "",
        &[
            ("TORWACHE_DNS_SERVER", &server),
            ("TORWACHE_PUBLIC_HOST", HOST),
        ],
    );
    let path = format!("/admin/v1/domains/{DOMAIN}");
    let a = p.admin("PUT", &path, Value::Null).json();
    let notice = a["notice"].as_str().unwrap();
    assert!(notice.contains("Entfernst"), "{notice}");
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "active", "{a}");

    dns.mute(true);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "active", "{a}");
    let said = a["status_text"].as_str().unwrap();
    assert!(said.contains("nicht abschließen"), "{said}");
    assert!(!said.contains("TORWACHE_PUBLIC"), "{said}");
    assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 200);

    // the server's own name has no DNS record: that is named, and it is a real fault
    dns.mute(false);
    dns.remove(HOST);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "failed");
    let said = a["status_text"].as_str().unwrap();
    assert!(
        said.contains(HOST) && said.contains("keinen DNS-Eintrag"),
        "{said}"
    );
}

#[test]
fn one_failed_lookup_of_the_server_name_keeps_an_active_domain() {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[V4], &[V6]);
    dns.cname(DOMAIN, HOST);
    let e = Env::new(CONFIG);
    let server = dns.address.to_string();
    let p = Program::start_with(
        &e,
        "",
        &[
            ("TORWACHE_DNS_SERVER", &server),
            ("TORWACHE_PUBLIC_HOST", HOST),
        ],
    );
    let path = format!("/admin/v1/domains/{DOMAIN}");
    let check = || {
        p.admin("POST", &format!("{path}/check"), Value::Null)
            .json()
    };
    p.admin("PUT", &path, Value::Null);
    assert_eq!(check()["state"], "active");

    for (kind, fault) in [(1, Fault::Lost), (28, Fault::Lost), (28, Fault::ServFail)] {
        dns.fault(HOST, kind, Some(fault));
        let a = check();
        assert_eq!(a["state"], "active", "type {kind}: {a}");
        let said = a["status_text"].as_str().unwrap();
        assert!(
            said.contains("nicht abschließen") && said.contains(HOST),
            "{said}"
        );
        assert!(
            !said.contains("Entferne") && !said.contains("passt nicht"),
            "{said}"
        );
        assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 200);
        dns.fault(HOST, kind, None);
    }

    // only an AAAA record and the server's A lookup fails: it must not pass unnoticed
    dns.addresses(DOMAIN, &[], &[V6]);
    assert_eq!(check()["state"], "failed");
    dns.fault(HOST, 1, Some(Fault::ServFail));
    let a = check();
    assert_eq!(a["state"], "failed", "{a}");
    let said = a["status_text"].as_str().unwrap();
    assert!(said.contains("nicht abschließen"), "{said}");
    dns.fault(HOST, 1, None);
    dns.cname(DOMAIN, HOST);
    assert_eq!(check()["state"], "active");

    // the server really has no IPv6 address (NOERROR without answer): that stays a fault
    dns.addresses(HOST, &[V4], &[]);
    dns.addresses(DOMAIN, &[V4], &[V6]);
    let a = check();
    assert_eq!(a["state"], "failed", "{a}");
    let said = a["status_text"].as_str().unwrap();
    assert!(said.contains("keine IPv6-Adresse"), "{said}");
    assert_eq!(via(&p, DOMAIN, "/turnstile/v0/api.js").status, 421);
}

#[test]
fn a_server_name_without_addresses_is_named_and_not_asked_to_be_set() {
    let dns = FakeDns::start();
    dns.addresses(HOST, &[], &[]);
    dns.cname(DOMAIN, HOST);
    let e = Env::new(CONFIG);
    let server = dns.address.to_string();
    let p = Program::start_with(
        &e,
        "",
        &[
            ("TORWACHE_DNS_SERVER", &server),
            ("TORWACHE_PUBLIC_HOST", HOST),
        ],
    );
    let path = format!("/admin/v1/domains/{DOMAIN}");
    p.admin("PUT", &path, Value::Null);
    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert_eq!(a["state"], "failed", "{a}");
    let said = a["status_text"].as_str().unwrap();
    assert!(
        said.contains(HOST) && said.contains("keinen A- und keinen AAAA-Eintrag"),
        "{said}"
    );
    assert!(!said.contains("TORWACHE_PUBLIC_HOST"), "{said}");
}

#[test]
fn the_texts_for_people_name_no_settings_and_ask_only_for_records_that_are_shown() {
    let dns = FakeDns::start();
    let server = dns.address.to_string();
    let e = Env::new(CONFIG);
    // the server does not know its own address
    let p = Program::start_with(&e, "", &[("TORWACHE_DNS_SERVER", &server)]);

    let list = p.admin("GET", "/admin/v1/domains", Value::Null).json();
    assert!(
        list["notice"].as_str().unwrap().contains("nur noch unter"),
        "{list}"
    );

    let path = format!("/admin/v1/domains/{DOMAIN}");
    let a = p.admin("PUT", &path, Value::Null).json();
    assert_eq!(a["dns_records"], json!([]));
    let said = a["status_text"].as_str().unwrap();
    assert!(!said.contains("Lege die DNS-Einträge an"), "{said}");
    assert!(said.contains("kennt seine eigene Adresse"), "{said}");

    let a = p
        .admin("POST", &format!("{path}/check"), Value::Null)
        .json();
    assert!(
        !a["status_text"].as_str().unwrap().contains("TORWACHE_"),
        "{a}"
    );
}
