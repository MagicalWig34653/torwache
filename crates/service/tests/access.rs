//! Who may use the management: persons with their passkeys, the optional password, and the keys
//! of AI assistants.

mod common;

use common::management::*;
use common::program::*;
use common::*;
use serde_json::{Value, json};

#[test]
fn a_person_is_invited_and_removed_but_the_last_one_stays() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let lino = enroll_first(&mut p, &mut phone, "Alex");

    let all = people(&p, &lino);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["name"], "Alex");
    assert_eq!(all[0]["me"], true);
    let alex_id = all[0]["id"].as_str().unwrap().to_string();

    // the last person cannot go
    let path = format!("/admin/v1/people/{alex_id}");
    let a = as_person(&p, &lino, "DELETE", &path, Value::Null);
    assert_eq!(a.status, 400, "{}", a.text);

    // an invitation is for a new person with the given name
    let code = link(&p, &lino, json!({"name": "Robin"}));
    let a = raw(
        &p,
        "POST",
        "/admin/v1/auth/register/options",
        &[],
        json!({"code": code}),
    );
    assert_eq!(a.json()["kind"], "invite", "{}", a.text);
    assert_eq!(a.json()["name"], "Robin");
    let mut laptop = authenticator(8);
    let a = register(&p, &mut laptop, &code, "ignored");
    assert_eq!(a.status, 200, "{}", a.text);
    let robin = cookie(&a);
    let all = people(&p, &robin);
    let names: Vec<&str> = all.iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Alex", "Robin"]);

    // a name exists once, also with other capitals
    let a = as_person(
        &p,
        &lino,
        "POST",
        "/admin/v1/setup-links",
        json!({"name": "robin"}),
    );
    assert_eq!(a.status, 400, "{}", a.text);

    // one more passkey for myself, and the last one of a person stays
    let code = link(&p, &lino, json!({}));
    let mut tablet = authenticator(9);
    let a = register(&p, &mut tablet, &code, "Tablet");
    assert_eq!(a.status, 200, "{}", a.text);
    let mine = &people(&p, &lino)[0];
    let keys = mine["passkeys"].as_array().unwrap();
    assert_eq!(keys.len(), 2, "{mine}");
    assert_eq!(keys[1]["label"], "Tablet");
    let key_path = |i: usize| format!("/admin/v1/passkeys/{}", keys[i]["id"].as_str().unwrap());
    let a = as_person(&p, &lino, "DELETE", &key_path(1), Value::Null);
    assert_eq!(a.status, 200, "{}", a.text);
    let a = as_person(&p, &lino, "DELETE", &key_path(0), Value::Null);
    assert_eq!(a.status, 400, "{}", a.text);

    // another person can be removed, their sessions end
    let robin_id = all[1]["id"].as_str().unwrap().to_string();
    let a = as_person(
        &p,
        &lino,
        "DELETE",
        &format!("/admin/v1/people/{robin_id}"),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let a = as_person(&p, &robin, "GET", "/admin/v1/integrations", Value::Null);
    assert_eq!(a.status, 401, "{}", a.text);

    // none of this is for agents
    for (method, path) in [
        ("GET", "/admin/v1/people"),
        ("GET", "/admin/v1/agent-keys"),
        ("POST", "/admin/v1/agent-keys"),
    ] {
        let a = p.admin(method, path, Value::Null);
        assert_eq!(a.status, 403, "{method} {path}: {}", a.text);
    }
}

#[test]
fn a_password_works_only_while_switched_on() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let alex = enroll_first(&mut p, &mut phone, "Alex");
    let info = |p: &Program| raw(p, "GET", "/admin/v1/auth/info", &[], Value::Null).json();
    assert_eq!(info(&p)["password_login"], false);

    let login = |p: &Program, name: &str, password: &str| {
        raw(
            p,
            "POST",
            "/admin/v1/auth/password-login",
            &[],
            json!({"name": name, "password": password}),
        )
    };
    // off: no password is set and none works
    let set = json!({"password": "correct horse battery staple"});
    let a = as_person(&p, &alex, "PUT", "/admin/v1/password", set.clone());
    assert_eq!(a.status, 400, "{}", a.text);
    let a = login(&p, "Alex", "correct horse battery staple");
    assert_eq!(a.status, 401, "{}", a.text);

    let on = json!({"on": true});
    let a = as_person(&p, &alex, "PUT", "/admin/v1/settings/password-login", on);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(info(&p)["password_login"], true);
    // too short is refused
    let a = as_person(
        &p,
        &alex,
        "PUT",
        "/admin/v1/password",
        json!({"password": "short"}),
    );
    assert_eq!(a.status, 400, "{}", a.text);
    let a = as_person(&p, &alex, "PUT", "/admin/v1/password", set);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(people(&p, &alex)[0]["has_password"], true);

    let a = login(&p, "alex", "correct horse battery staple");
    assert_eq!(a.status, 200, "{}", a.text);
    let with_password = cookie(&a);
    let a = as_person(
        &p,
        &with_password,
        "GET",
        "/admin/v1/integrations",
        Value::Null,
    );
    assert_eq!(a.status, 200);
    // wrong name and wrong password read the same, and guessing is slowed down
    let wrong = login(&p, "Alex", "wrong password here");
    let unknown = login(&p, "Nobody", "wrong password here");
    assert_eq!(wrong.status, 401);
    assert_eq!(wrong.text, unknown.text);
    let mut last = 401;
    for _ in 0..8 {
        last = login(&p, "Alex", "wrong password here").status;
    }
    assert_eq!(last, 429);

    // switching off ends the sessions that came by password; the passkey one stays
    let off = json!({"on": false});
    let a = as_person(&p, &alex, "PUT", "/admin/v1/settings/password-login", off);
    assert_eq!(a.status, 200, "{}", a.text);
    let a = as_person(
        &p,
        &with_password,
        "GET",
        "/admin/v1/integrations",
        Value::Null,
    );
    assert_eq!(a.status, 401, "{}", a.text);
    let a = as_person(&p, &alex, "GET", "/admin/v1/integrations", Value::Null);
    assert_eq!(a.status, 200);
}

#[test]
fn guesses_that_arrive_at_once_are_slowed_down_too() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let alex = enroll_first(&mut p, &mut phone, "Alex");
    let on = json!({"on": true});
    as_person(&p, &alex, "PUT", "/admin/v1/settings/password-login", on);
    let set = json!({"password": "correct horse battery staple"});
    let a = as_person(&p, &alex, "PUT", "/admin/v1/password", set);
    assert_eq!(a.status, 200, "{}", a.text);

    let address = p.management.unwrap();
    let login = |password: &str| {
        let body = json!({"name": "Alex", "password": password}).to_string();
        send(address, "POST", "/admin/v1/auth/password-login", &[], &body).status
    };
    // logins that work do not use up the attempts
    for _ in 0..8 {
        assert_eq!(login("correct horse battery staple"), 200);
    }

    let gate = std::sync::Barrier::new(60);
    let statuses: Vec<u16> = std::thread::scope(|s| {
        let guesses: Vec<_> = (0..60)
            .map(|_| {
                s.spawn(|| {
                    gate.wait();
                    login("wrong password here")
                })
            })
            .collect();
        guesses.into_iter().map(|g| g.join().unwrap()).collect()
    });
    let checked = statuses.iter().filter(|&&s| s == 401).count();
    let slowed = statuses.iter().filter(|&&s| s == 429).count();
    assert!(checked <= 5, "{checked} guesses were checked: {statuses:?}");
    assert_eq!(checked + slowed, 60, "{statuses:?}");
}

#[test]
fn an_assistant_key_reads_or_also_changes_and_can_be_taken_away() {
    let e = Env::new(CONFIG);
    let mut p = start(&e);
    let mut phone = authenticator(7);
    let alex = enroll_first(&mut p, &mut phone, "Alex");
    let make = |p: &Program, name: &str, write: bool| {
        let a = as_person(
            p,
            &alex,
            "POST",
            "/admin/v1/agent-keys",
            json!({"name": name, "write": write}),
        );
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()
    };
    let reader = make(&p, "Reader", false);
    let writer = make(&p, "Writer", true);
    let key = |v: &Value| v["key"].as_str().unwrap().to_string();

    let tool = |p: &Program, key: &str, name: &str, args: Value| {
        let bearer = format!("Bearer {key}");
        raw(
            p,
            "POST",
            "/mcp",
            &[("Authorization", &bearer)],
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                   "params": {"name": name, "arguments": args}}),
        )
    };
    let a = tool(&p, &key(&reader), "list_integrations", json!({}));
    assert_eq!(a.status, 200, "{}", a.text);
    assert_ne!(a.json()["result"]["isError"], true, "{}", a.text);
    // a clear answer, and nothing happens
    let change = json!({"settings": {"pow": {"bits": 11}}});
    let a = tool(&p, &key(&reader), "update_defaults", change.clone());
    assert_eq!(a.json()["result"]["isError"], true, "{}", a.text);
    assert!(a.text.contains("only read"), "{}", a.text);
    let old = tool(&p, &key(&reader), "set_defaults", change.clone());
    assert!(old.text.contains("only read"), "{}", old.text);
    let a = tool(&p, &key(&writer), "update_defaults", change);
    assert_ne!(a.json()["result"]["isError"], true, "{}", a.text);
    let changes = p
        .admin("GET", "/admin/v1/changes?limit=1", Value::Null)
        .json();
    assert_eq!(changes["changes"][0]["actor"], "Writer");

    // only the digest is kept, the list never shows a key
    let a = as_person(&p, &alex, "GET", "/admin/v1/agent-keys", Value::Null);
    assert!(!a.text.contains(&key(&writer)), "{}", a.text);
    assert_eq!(a.json()["keys"].as_array().unwrap().len(), 2);
    // the key is for MCP only
    let bearer = format!("Bearer {}", key(&writer));
    let a = raw(
        &p,
        "GET",
        "/admin/v1/integrations",
        &[("Authorization", &bearer)],
        Value::Null,
    );
    assert_eq!(a.status, 401, "{}", a.text);

    let id = writer["id"].as_str().unwrap();
    let a = as_person(
        &p,
        &alex,
        "DELETE",
        &format!("/admin/v1/agent-keys/{id}"),
        Value::Null,
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let a = tool(&p, &key(&writer), "list_integrations", json!({}));
    assert_eq!(a.status, 401, "{}", a.text);
}

#[test]
fn a_session_says_who_it_is() {
    let e = Env::new(CONFIG);
    let mut p = Program::start_with(
        &e,
        "",
        &[
            ("TORWACHE_ADMIN_ORIGIN", PAGE),
            ("TORWACHE_PUBLIC_URL", "https://torwache.example.org"),
        ],
    );
    let mut phone = authenticator(7);
    let alex = enroll_first(&mut p, &mut phone, "Alex");
    let a = as_person(&p, &alex, "GET", "/admin/v1/auth/session", Value::Null);
    let v = a.json();
    assert_eq!(v["kind"], "session");
    assert_eq!(v["actor"], "Alex");
    assert_eq!(v["public_url"], "https://torwache.example.org");
}
