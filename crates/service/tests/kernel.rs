//! Core of the service with a set clock: rate, settings, changes, restart, flow.

mod common;

use common::*;
use serde_json::json;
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
            form: "",
            retry: false,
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

/// One address sends `per_window` challenges in each of `windows` rate windows of five minutes:
/// the bits of every one of them.
fn paced(s: &Service, from: &str, per_window: u64, windows: u64) -> Vec<u8> {
    let step = 300_000 / per_window;
    (0..windows)
        .flat_map(|w| (0..per_window).map(move |n| T + w * 300_000 + n * step))
        .map(|now| contact(s, from, false, now).unwrap().bits)
        .collect()
}

#[test]
fn an_address_pacing_itself_under_the_window_limit_is_slowed_by_the_hour() {
    let e = Env::new(CONFIG);
    let s = e.service();
    // 127 per window never reaches `slow_at`; 4 times `slow_at` within an hour does
    let bits = paced(&s, "198.51.100.8", 127, 12);
    let base = bits[0];
    assert!(
        bits[..511].iter().all(|&b| b <= base + 2),
        "before the hour limit"
    );
    assert!(
        bits[511..].iter().all(|&b| b == base + 4),
        "from the 512th on"
    );
    // the next hour starts afresh
    let later = contact(&s, "198.51.100.8", false, T + 3_600_000).unwrap();
    assert_eq!(later.bits, base);
}

#[test]
fn a_group_that_stays_under_the_window_threshold_all_hour_pays_nothing() {
    let e = Env::new(CONFIG);
    let s = e.service();
    // 39 per five minutes, 468 an hour
    let bits = paced(&s, "198.51.100.9", 39, 24);
    assert!(bits.iter().all(|&b| b == bits[0]));
}

#[test]
fn rate_raises_from_40_and_slows_from_128_but_never_rejects() {
    let e = Env::new(CONFIG);
    let s = e.service();
    for n in 1..=2000 {
        let bits = contact(&s, "198.51.100.7", false, T + n).unwrap().bits;
        let expected = match n {
            ..40 => 10,
            40..128 => 12,
            _ => 14,
        };
        assert_eq!(bits, expected, "challenge {n}");
    }
    assert_eq!(counted(&s, "contact", "rate_raised"), 88);
    assert_eq!(counted(&s, "contact", "rate_slowed"), 1873);
    // another IP and another integration count on their own
    assert_eq!(
        contact(&s, "198.51.100.8", false, T + 3000).unwrap().bits,
        10
    );
    for _ in 1..120 {
        assert_eq!(partner(&s, "198.51.100.7", T + 3000).unwrap().bits, 10);
    }
    assert_eq!(partner(&s, "198.51.100.7", T + 3000).unwrap().bits, 12);
    assert_eq!(counted(&s, "partner", "rate_raised"), 1);
    // after a flood the address stays slowed for the rest of the hour, not only for the window
    let at = |now| contact(&s, "198.51.100.7", false, now).unwrap().bits;
    assert_eq!(at(T + 300_001), 14);
    assert_eq!(at(T + 3_600_001), 10);
}

#[test]
fn rate_counts_ipv6_per_64_network_and_ipv4_in_ipv6_like_ipv4() {
    let e = Env::new(&CONFIG.replace(
        "pow = { bits = 10 }",
        "pow = { bits = 10 }\nrate = { raise_at = 2, slow_at = 3 }",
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
            "pow = { bits = 10 }\nrate = { raise_at = 1, slow_at = 2 }\n\
             automation = { mode = \"raise\" }",
        )
        .replace("rate = { raise_at = 120, slow_at = 400 }\n", "");
    let e = Env::new(&config);
    let s = e.service();
    for _ in 0..5 {
        let request = Request {
            sitekey: "sk_partner_0002",
            action: "contact",
            automation: true,
            form: "",
            retry: false,
        };
        let c = s.challenge(&request, Some(ORIGIN_PARTNER), ip("192.0.2.77"), T);
        assert_eq!(c.map(|c| c.bits), Ok(10));
    }
    assert_eq!(partner(&s, "198.51.100.1", T).map(|c| c.bits), Ok(12));
    assert_eq!(partner(&s, "198.51.100.1", T).map(|c| c.bits), Ok(14));
}

#[test]
fn automation_surcharge_per_mode_and_at_most_6_bits_together() {
    let e = Env::new(CONFIG);
    let s = e.service();
    assert_eq!(contact(&s, "198.51.100.1", true, T).unwrap().bits, 12);
    assert_eq!(counted(&s, "contact", "automation_hit"), 1);
    assert_eq!(counted(&s, "contact", "automation_raised"), 1);
    let request = Request {
        sitekey: "sk_partner_0002",
        action: "contact",
        automation: true,
        form: "",
        retry: false,
    };
    // the default is count only
    let c = s.challenge(&request, Some(ORIGIN_PARTNER), ip("198.51.100.1"), T);
    assert_eq!(c.unwrap().bits, 10);
    assert_eq!(counted(&s, "partner", "automation_hit"), 1);
    assert_eq!(counted(&s, "partner", "automation_raised"), 0);

    let patch = json!({"automation": {"extra_bits": 6}, "rate": {"raise_at": 1}});
    s.set_integration("contact", &patch, false, &tester())
        .unwrap();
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
    assert_eq!(counted(&s, "contact", "too_early"), 1);
    assert!(
        s.solve(&c.challenge, nonce, ip("198.51.100.1"), T + 1500)
            .is_ok()
    );
    assert_eq!(s.health()["contact"], "ok");

    let patch = json!({"automation": null, "min_age": {"mode": "off"}});
    s.set_integration("contact", &patch, false, &tester())
        .unwrap();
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
fn a_wrong_change_keeps_the_last_good_settings() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let pending = token(&s, T);
    for (patch, clue) in [
        (json!({"pow": {"bits": 99}}), "pow.bits"),
        (json!({"powr": {"bits": 11}}), "powr"),
        (json!({"sitekey": "sk_x"}), "sitekey"),
        (json!({"rate": {"slow_at": 1}}), "slow_at"),
    ] {
        let error = s.set_defaults(&patch, false, &tester()).unwrap_err();
        assert!(error.message().contains(clue), "{error:?}");
        assert_eq!(contact(&s, "198.51.100.1", false, T).unwrap().bits, 10);
    }
    let better = json!({"pow": {"bits": 11}});
    s.set_defaults(&better, true, &tester()).unwrap();
    assert_eq!(contact(&s, "198.51.100.1", false, T).unwrap().bits, 10);
    s.set_defaults(&better, false, &tester()).unwrap();
    assert_eq!(contact(&s, "198.51.100.1", false, T).unwrap().bits, 11);
    assert_eq!(accept(&s, &pending, T + 3000), Ok(()));
}

#[test]
fn new_values_apply_only_to_new_challenges() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let old = contact(&s, "198.51.100.1", false, T).unwrap();
    let patch = json!({"pow": {"bits": 20}, "min_age": {"seconds": 5}});
    s.set_defaults(&patch, false, &tester()).unwrap();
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
fn without_the_database_nothing_from_before_the_start_is_valid() {
    let e = Env::new(CONFIG);
    let t = token(&e.service(), T);
    for file in ["torwache.db", "torwache.db-wal", "torwache.db-shm"] {
        let _ = std::fs::remove_file(e.path(file));
    }
    let s = Service::start(e.paths(), &[], T + 5000).unwrap();
    assert_eq!(accept(&s, &t, T + 6000), Err(Reason::BeforeStart));
    assert_eq!(accept(&s, &token(&s, T + 6000), T + 9000), Ok(()));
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
    let count = |name| counted(&s, "contact", name);
    assert_eq!(count("ok"), 1);
    // once when solving, once when verifying
    assert_eq!(count("expired"), 2);
    assert_eq!(count("bad_secret"), 1);
    assert_eq!(count("wrong_action"), 1);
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

/// `count` challenges of different visitors, all at `now`.
fn visitors(s: &Service, count: u32, now: u64) {
    for n in 0..count {
        let from = format!("10.{}.{}.{}", n / 65536, n / 256 % 256, n % 256);
        contact(s, &from, false, now).unwrap();
    }
}

/// What the overview says about unusual traffic of `contact`.
fn surge(s: &Service, now: u64) -> serde_json::Value {
    let all = s.statistics(&Default::default(), now).unwrap();
    all["integrations"]["contact"]["surge"].clone()
}

const HOUR: u64 = 3_600_000;

#[test]
fn many_addresses_at_once_show_as_a_surge_over_the_usual_hour() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let start = T - T % HOUR;
    // a week with a busiest hour of 50 a day
    for day in 1..=7 {
        visitors(&s, 50, start - day * 24 * HOUR);
    }
    // three times the usual peak is the limit
    visitors(&s, 149, start);
    assert_eq!(surge(&s, start), serde_json::Value::Null);
    visitors(&s, 1, start);
    let expected = json!({"time": start, "hours": 1, "challenges": 150, "usual": 50});
    assert_eq!(surge(&s, start), expected);
    // still told in the next hour, then over
    assert_eq!(surge(&s, start + HOUR), expected);
    assert_eq!(surge(&s, start + 2 * HOUR), serde_json::Value::Null);
}

#[test]
fn a_quiet_form_needs_a_hundred_challenges_and_a_day_of_history_for_a_surge() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let start = T - T % HOUR;
    // nothing to compare with: no judgement
    visitors(&s, 500, start);
    assert_eq!(surge(&s, start), serde_json::Value::Null);

    let e = Env::new(CONFIG);
    let s = e.service();
    visitors(&s, 2, start - 48 * HOUR);
    visitors(&s, 99, start);
    assert_eq!(surge(&s, start), serde_json::Value::Null);
    visitors(&s, 1, start);
    assert_eq!(surge(&s, start)["challenges"], 100);
}

#[test]
fn a_surge_is_logged_once_per_hour_without_any_address() {
    let e = Env::new(CONFIG);
    let s = e.service();
    let start = T - T % HOUR;
    visitors(&s, 2, start - 48 * HOUR);
    assert!(s.surge_warnings(start).is_empty());
    visitors(&s, 120, start);
    assert_eq!(
        s.surge_warnings(start),
        [
            "warning: [integration.contact] unusual traffic: 120 challenges within one hour, usually at most 2"
        ]
    );
    // the same hour is told once, also when it is seen again in the next one
    assert!(s.surge_warnings(start + 10_000).is_empty());
    assert!(s.surge_warnings(start + HOUR).is_empty());
}

/// A form with 100 challenges a day; returns the service and the start of the current hour.
fn ordinary_week(e: &Env) -> (Service, u64) {
    let s = e.service();
    let start = T - T % HOUR;
    for day in 1..=7 {
        visitors(&s, 100, start - day * 24 * HOUR);
    }
    (s, start)
}

#[test]
fn a_sender_below_the_hourly_floor_shows_over_a_day() {
    let e = Env::new(CONFIG);
    let (s, start) = ordinary_week(&e);
    // never 100 within one hour
    for ago in [3, 2, 1] {
        visitors(&s, 99, start - ago * HOUR);
    }
    visitors(&s, 2, start);
    assert_eq!(surge(&s, start), serde_json::Value::Null);
    // three times the usual day is the limit
    visitors(&s, 1, start);
    let expected = json!({"time": start - 23 * HOUR, "hours": 24, "challenges": 300, "usual": 100});
    assert_eq!(surge(&s, start), expected);
}

#[test]
fn a_day_needs_three_hundred_challenges_and_a_full_day_before_it() {
    // one quiet day before the window
    let e = Env::new(CONFIG);
    let s = e.service();
    let start = T - T % HOUR;
    visitors(&s, 2, start - 48 * HOUR);
    for ago in [3, 2, 1] {
        visitors(&s, 99, start - ago * HOUR);
    }
    visitors(&s, 2, start);
    assert_eq!(surge(&s, start), serde_json::Value::Null);
    visitors(&s, 1, start);
    assert_eq!(surge(&s, start)["challenges"], 300);

    // history that reaches only into the window: nothing to compare with
    let e = Env::new(CONFIG);
    let s = e.service();
    visitors(&s, 2, start - 23 * HOUR);
    for ago in [3, 2, 1, 0] {
        visitors(&s, 99, start - ago * HOUR);
    }
    assert_eq!(surge(&s, start), serde_json::Value::Null);
}

#[test]
fn a_surge_over_a_day_is_logged_once_a_day() {
    let e = Env::new(CONFIG);
    let (s, start) = ordinary_week(&e);
    for ago in [3, 2, 1, 0] {
        visitors(&s, 99, start - ago * HOUR);
    }
    assert_eq!(
        s.surge_warnings(start),
        [
            "warning: [integration.contact] unusual traffic: 396 challenges within 24 hours, usually at most 100"
        ]
    );
    // the window moves on every hour, the message does not repeat with it
    assert!(s.surge_warnings(start + HOUR).is_empty());
    assert!(s.surge_warnings(start + 20 * HOUR).is_empty());
    for ago in [3, 2, 1, 0] {
        visitors(&s, 99, start + (24 - ago) * HOUR);
    }
    assert_eq!(s.surge_warnings(start + 24 * HOUR).len(), 1);
}
