//! Core of the service with a set clock: rate, settings, reload, restart, flow.

mod common;

use common::*;
use service::{Rejection, Request, Service};
use verification::Reason;

fn accept(s: &Service, token: &str, now: u64) -> Result<(), Reason> {
    s.verify(SECRET_CONTACT, token, "contact", now).map(|_| ())
}

#[test]
fn the_whole_way_names_host_action_and_time() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let t = token(&s, T);
    let c = s.verify(SECRET_CONTACT, &t, "contact", T + 3000).unwrap();
    assert_eq!(
        (c.hostname.as_str(), c.action.as_str(), c.issued_ms),
        ("www.example.org", "contact", T + 2000)
    );
}

#[test]
fn sitekey_origin_and_action_are_checked() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let with = |sitekey: &str, action: &str, origin: Option<&str>| {
        let request = Request {
            sitekey,
            action,
            automation: false,
        };
        s.challenge(&request, origin, ip("198.51.100.1"), T)
            .map(|_| ())
    };
    let ok = Some(ORIGIN_CONTACT);
    assert_eq!(
        with("sk_foreign", "contact", ok),
        Err(Rejection::UnknownSitekey)
    );
    for origin in [
        None,
        Some("null"),
        Some("www.example.org"),
        Some("https://example.org"),
        Some("https://www.example.org.example.com"),
        Some(ORIGIN_PARTNER),
    ] {
        assert_eq!(
            with("sk_contact_0001", "contact", origin),
            Err(Rejection::BadOrigin),
            "{origin:?}"
        );
    }
    let long = "a".repeat(65);
    for action in ["", long.as_str()] {
        assert_eq!(
            with("sk_contact_0001", action, ok),
            Err(Rejection::BadRequest)
        );
    }
    assert_eq!(
        with(
            "sk_contact_0001",
            "contact",
            Some("https://WWW.example.org:8443")
        ),
        Ok(())
    );
}

#[test]
fn rate_raises_from_40_and_rejects_from_128_per_integration_and_ip() {
    let e = Env::new(CONFIG);
    let s = e.service();
    for n in 1..128 {
        let bits = contact(&s, "198.51.100.7", false, T + n).unwrap().bits;
        assert_eq!(bits, if n < 40 { 10 } else { 12 }, "challenge {n}");
    }
    assert_eq!(
        contact(&s, "198.51.100.7", false, T + 100_001),
        Err(Rejection::Rate { retry_after_s: 200 })
    );
    // another IP and another integration count on their own
    assert_eq!(
        contact(&s, "198.51.100.8", false, T + 200).unwrap().bits,
        10
    );
    for _ in 1..120 {
        assert_eq!(partner(&s, "198.51.100.7", T + 200).unwrap().bits, 10);
    }
    assert_eq!(partner(&s, "198.51.100.7", T + 200).unwrap().bits, 12);
    assert_eq!(s.counters()["partner"]["rate_raised"], 1);
    // a new window, rejected requests did not extend it
    assert_eq!(
        contact(&s, "198.51.100.7", false, T + 300_001)
            .unwrap()
            .bits,
        10
    );
}

#[test]
fn rate_counts_ipv6_per_64_network_and_ipv4_in_ipv6_like_ipv4() {
    let e = Env::new(&CONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nrate = { raise_at = 2, reject_at = 3 }",
    ));
    let s = e.service();
    let bits = |from: &str| contact(&s, from, false, T).map(|c| c.bits);
    assert_eq!(bits("2001:db8:1:2::1"), Ok(10));
    assert_eq!(bits("2001:db8:1:2:ffff::9"), Ok(12));
    assert_eq!(bits("2001:db8:1:3::1"), Ok(10));
    assert_eq!(bits("203.0.113.5"), Ok(10));
    assert_eq!(bits("::ffff:203.0.113.5"), Ok(12));
}

#[test]
fn the_exemption_list_exempts_from_rate_and_signals() {
    // rate and automation flag from [defaults], `partner` without its own rate
    let config = CONFIG
        .replace(
            "pow = { bits = 10 }",
            "pow = { bits = 10 }\nrate = { raise_at = 1, reject_at = 2 }\n\
             automation = { mode = \"raise\" }",
        )
        .replace("rate = { raise_at = 120, reject_at = 400 }\n", "");
    let e = Env::new(&config);
    let s = e.service();
    for _ in 0..5 {
        let request = Request {
            sitekey: "sk_partner_0002",
            action: "contact",
            automation: true,
        };
        let c = s.challenge(&request, Some(ORIGIN_PARTNER), ip("192.0.2.77"), T);
        assert_eq!(c.map(|c| c.bits), Ok(10));
    }
    assert_eq!(partner(&s, "198.51.100.1", T).map(|c| c.bits), Ok(12));
    assert!(partner(&s, "198.51.100.1", T).is_err());
}

#[test]
fn automation_surcharge_per_mode_and_at_most_6_bits_together() {
    let e = Env::new(CONFIG);
    let s = e.service();
    assert_eq!(contact(&s, "198.51.100.1", true, T).unwrap().bits, 12);
    assert_eq!(s.counters()["contact"]["automation_hit"], 1);
    assert_eq!(s.counters()["contact"]["automation_raised"], 1);
    let request = Request {
        sitekey: "sk_partner_0002",
        action: "contact",
        automation: true,
    };
    // the default is count only
    let c = s.challenge(&request, Some(ORIGIN_PARTNER), ip("198.51.100.1"), T);
    assert_eq!(c.unwrap().bits, 10);
    assert_eq!(s.counters()["partner"]["automation_hit"], 1);
    assert_eq!(s.counters()["partner"].get("automation_raised"), None);

    e.write_config(&CONFIG.replace(
        "automation = { mode = \"raise\" }",
        "automation = { mode = \"raise\", extra_bits = 6 }\n\
         rate = { raise_at = 1 }",
    ));
    s.reload().unwrap();
    assert_eq!(contact(&s, "198.51.100.2", true, T).unwrap().bits, 16);
}

#[test]
fn the_minimum_age_applies_and_can_be_switched_off() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let c = contact(&s, "198.51.100.1", false, T).unwrap();
    let nonce = compute(&c.challenge, c.bits);
    assert_eq!(
        s.solve(&c.challenge, nonce, ip("198.51.100.1"), T + 1499),
        Err(Reason::TooEarly)
    );
    assert_eq!(s.counters()["contact"]["too_early"], 1);
    assert!(
        s.solve(&c.challenge, nonce, ip("198.51.100.1"), T + 1500)
            .is_ok()
    );
    assert_eq!(s.health()["contact"], "ok");

    e.write_config(&CONFIG.replace(
        "automation = { mode = \"raise\" }",
        "min_age = { mode = \"off\" }",
    ));
    s.reload().unwrap();
    assert_eq!(s.health()["contact"], "weakened");
    assert_eq!(s.health()["partner"], "ok");
    let c = contact(&s, "198.51.100.1", false, T).unwrap();
    assert!(
        s.solve(
            &c.challenge,
            compute(&c.challenge, c.bits),
            ip("198.51.100.1"),
            T
        )
        .is_ok()
    );
}

#[test]
fn reloading_a_broken_file_keeps_the_last_good_one() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let pending = token(&s, T);
    let new = CONFIG.replace("bits = 10", "bits = 11");
    for (broken, clue) in [
        (new.replace("bits = 11", "bits = 99"), "pow.bits"),
        (new.replace("[defaults]", "[defautls]"), "defautls"),
        (new.replace("/partner_secret", "/missing"), "missing"),
        ("".into(), "no integration"),
    ] {
        e.write_config(&broken);
        let error = s.reload().unwrap_err();
        assert!(error.contains(clue), "{error}");
        assert_eq!(contact(&s, "198.51.100.1", false, T).unwrap().bits, 10);
    }
    e.write_config(&new);
    s.reload().unwrap();
    assert_eq!(contact(&s, "198.51.100.1", false, T).unwrap().bits, 11);
    assert_eq!(accept(&s, &pending, T + 3000), Ok(()));
}

#[test]
fn new_values_apply_only_to_new_challenges() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let old = contact(&s, "198.51.100.1", false, T).unwrap();
    e.write_config(&CONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 20 }\nmin_age = { seconds = 5 }",
    ));
    s.reload().unwrap();
    let nonce = compute(&old.challenge, old.bits);
    let t = s
        .solve(&old.challenge, nonce, ip("198.51.100.1"), T + 2000)
        .unwrap();
    assert_eq!(accept(&s, &t, T + 3000), Ok(()));
}

#[test]
fn a_restart_between_solving_and_submitting_and_never_twice() {
    let e = Env::new(CONFIG);
    let t = token(&e.service(), T);
    let second = e.service();
    assert_eq!(accept(&second, &t, T + 10_000), Ok(()));
    assert_eq!(accept(&second, &t, T + 10_001), Err(Reason::Used));
    assert_eq!(accept(&e.service(), &t, T + 20_000), Err(Reason::Used));
}

#[test]
fn without_a_used_file_nothing_from_before_the_start_is_valid() {
    let e = Env::new(CONFIG);
    let t = token(&e.service(), T);
    std::fs::remove_file(e.path("used")).unwrap();
    let s = Service::start(e.paths(), &[], T + 5000).unwrap();
    assert_eq!(accept(&s, &t, T + 6000), Err(Reason::BeforeStart));
    assert_eq!(accept(&s, &token(&s, T + 6000), T + 9000), Ok(()));
}

#[test]
fn an_unwritable_used_file_is_no_verdict_about_the_token() {
    let e = Env::new(CONFIG);
    let mut paths = e.paths();
    paths.used = e.path("does-not-exist/used");
    let s = Service::start(paths, &[], T - 1).unwrap();
    assert_eq!(
        accept(&s, &token(&s, T), T + 3000),
        Err(Reason::Unavailable)
    );
}

#[test]
fn expiry_and_foreign_integration() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let c = contact(&s, "198.51.100.1", false, T).unwrap();
    let nonce = compute(&c.challenge, c.bits);
    assert_eq!(
        s.solve(&c.challenge, nonce, ip("198.51.100.1"), T + 300_000),
        Err(Reason::Expired)
    );
    let t = token(&s, T);
    assert_eq!(accept(&s, &t, T + 302_000), Err(Reason::Expired));
    assert_eq!(
        s.verify(SECRET_PARTNER, &t, "contact", T + 3000)
            .unwrap_err(),
        Reason::BadSecret
    );
    assert_eq!(
        s.verify(SECRET_CONTACT, &t, "other", T + 3000).unwrap_err(),
        Reason::WrongAction
    );
    assert_eq!(accept(&s, &t, T + 3000), Ok(()));
    let c = s.counters();
    assert_eq!(c["contact"]["ok"], 1);
    // once when solving, once when verifying
    assert_eq!(c["contact"]["expired"], 2);
    assert_eq!(c["contact"]["bad_secret"], 1);
    assert_eq!(c["contact"]["wrong_action"], 1);
}

#[test]
fn a_failed_start_says_why() {
    let e = Env::new(CONFIG);
    let error = |e: &Env| Service::start(e.paths(), &[], T).err().unwrap();
    e.write("key", "too short");
    assert!(error(&e).contains("32 bytes"));
    e.write("key", &"k".repeat(32));
    e.write("partner_secret", "short");
    let f = error(&e);
    assert!(f.contains("partner") && f.contains("16"), "{f}");
    assert!(!f.contains("short\n"));
}

#[test]
fn the_example_file_fits_the_current_service() {
    let toml = include_str!("../../../example/torwache.toml");
    verification::settings::load(toml, ALL_LISTS).unwrap();
}
