//! The core as a host system uses it: settings, a store of its own and a clock. No network, no
//! files.

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use verification::settings::{self, IpList};
use verification::{
    Count, Guard, Reason, Request, Resolution, Settings, SigningKey, StatisticsError,
    StatisticsQuery, Store,
};

const T: u64 = 1_800_000_000_000;
const SECRET: &str = "secret-of-the-signup-form";

const CONFIG: &str = r#"
[defaults]
pow = { bits = 10 }

[integration.signup]
sitekey = "sk_signup"
secret_file = "unused-by-the-host"
hosts = ["www.example.org"]
ip_lists = { tor = "raise" }
rate = { raise_at = 2, slow_at = 3 }

[integration.quiet]
active = "off"
sitekey = "sk_quiet"
secret_file = "unused-by-the-host"
hosts = ["quiet.example.org"]
rate = { raise_at = 1, slow_at = 1 }
"#;

#[derive(Default, Clone)]
struct HostStore {
    used: Arc<Mutex<HashSet<String>>>,
    counts: Arc<Mutex<Vec<Count>>>,
}

impl HostStore {
    /// The sum of one name for one integration.
    fn sum(&self, integration: &str, name: &str) -> u64 {
        let counts = self.counts.lock().unwrap();
        let ours = counts
            .iter()
            .filter(|c| c.integration == integration && c.name == name)
            .filter(|c| c.resolution == Resolution::Hour);
        ours.map(|c| c.count).sum()
    }
}

impl Store for HostStore {
    fn consume(&self, id: &str, _challenge: u64, _until: u64, _now: u64) -> Result<(), Reason> {
        if self.used.lock().unwrap().insert(id.into()) {
            Ok(())
        } else {
            Err(Reason::Used)
        }
    }

    /// Adds up what has the same slot, as a database row with a key would.
    fn add(&self, counts: &[Count]) -> Result<(), String> {
        let mut kept = self.counts.lock().unwrap();
        for c in counts {
            let same = |k: &&mut Count| {
                (&k.integration, &k.name, k.resolution, k.time_ms)
                    == (&c.integration, &c.name, c.resolution, c.time_ms)
            };
            match kept.iter_mut().find(same) {
                Some(k) => k.count += c.count,
                None => kept.push(c.clone()),
            }
        }
        Ok(())
    }

    fn counts(
        &self,
        resolution: Resolution,
        from_ms: u64,
        to_ms: u64,
    ) -> Result<Vec<Count>, String> {
        let kept = self.counts.lock().unwrap();
        let wanted =
            |c: &&Count| c.resolution == resolution && (from_ms..to_ms).contains(&c.time_ms);
        Ok(kept.iter().filter(wanted).cloned().collect())
    }

    fn forget_counts(&self, resolution: Resolution, before_ms: u64) -> Result<(), String> {
        let mut kept = self.counts.lock().unwrap();
        kept.retain(|c| c.resolution != resolution || c.time_ms >= before_ms);
        Ok(())
    }
}

fn guard() -> Guard {
    guard_with(&HostStore::default())
}

fn guard_with(store: &HostStore) -> Guard {
    let integrations = settings::load(CONFIG, &[IpList::Tor]).unwrap();
    let settings = Settings::new(integrations, |name, _| {
        Ok(match name {
            "signup" => SECRET.into(),
            _ => b"secret-of-the-quiet-form".to_vec(),
        })
    })
    .unwrap();
    let key = SigningKey::new(&[7; 32]).unwrap();
    Guard::new(key, settings, &[IpList::Tor], Box::new(store.clone()))
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn request(sitekey: &str) -> Request<'_> {
    Request {
        sitekey,
        action: "signup",
        automation: false,
        form: "",
        retry: false,
    }
}

fn solve(guard: &Guard, sitekey: &str, origin: &str, from: &str) -> String {
    let c = guard
        .challenge(&request(sitekey), Some(origin), ip(from), T)
        .unwrap();
    let nonce = (0..)
        .find(|&n| verification::leading_zero_bits(&c.challenge, n) >= u32::from(c.bits))
        .unwrap();
    guard
        .solve(&c.challenge, nonce, ip(from), T + 2000)
        .unwrap()
}

#[test]
fn a_host_system_runs_the_whole_flow_with_its_own_store() {
    let store = HostStore::default();
    let guard = guard_with(&store);
    let token = solve(
        &guard,
        "sk_signup",
        "https://www.example.org",
        "198.51.100.7",
    );
    let ok = guard.verify(SECRET, &token, "signup", T + 3000).unwrap();
    assert_eq!(ok.hostname, "www.example.org");
    assert_eq!(
        guard
            .verify(SECRET, &token, "signup", T + 3000)
            .unwrap_err(),
        Reason::Used
    );

    // counts reach the store when the host asks for it, once, in hours
    assert_eq!(store.sum("signup", "ok"), 0);
    guard.flush().unwrap();
    guard.flush().unwrap();
    let of = |name| store.sum("signup", name);
    assert_eq!(
        (of("challenge"), of("solved"), of("ok"), of("used")),
        (1, 1, 1, 1)
    );
    // every check of a token, accepted or not
    assert_eq!(of("verification"), 2);
    let counts = store.counts.lock().unwrap();
    assert!(
        counts
            .iter()
            .all(|c| c.time_ms == T - T % c.resolution.width_ms())
    );
}

#[test]
fn rate_and_ip_lists_live_in_the_core() {
    let guard = guard();
    let list: String = (0..300)
        .map(|i| format!("5.0.{}.{}\n", i / 200, i % 200))
        .collect();
    guard
        .update_list(IpList::Tor, &[format!("{list}5.200.0.9\n")], T)
        .unwrap();
    let from = |ip_text: &str| {
        guard.challenge(
            &request("sk_signup"),
            Some("https://www.example.org"),
            ip(ip_text),
            T,
        )
    };
    assert_eq!(from("5.200.0.9").unwrap().bits, 12, "tor raises");
    assert_eq!(from("198.51.100.1").unwrap().bits, 10);
    assert_eq!(from("198.51.100.1").unwrap().bits, 12, "rate raises");
    assert_eq!(from("198.51.100.1").unwrap().bits, 14, "rate slows");
}

/// A sender that spreads over many listed addresses stays below the rate per address. In
/// `raise` mode the list as a whole has a threshold, from which its addresses cost more.
#[test]
fn a_flood_from_many_listed_addresses_costs_more_and_is_never_refused() {
    let store = HostStore::default();
    let guard = guard_with(&store);
    let list: String = (0..300)
        .map(|i| format!("5.0.{}.{}\n", i / 200, i % 200))
        .collect();
    guard.update_list(IpList::Tor, &[list], T).unwrap();
    let bits = |from: &str, now: u64| {
        let origin = Some("https://www.example.org");
        let issued = guard.challenge(&request("sk_signup"), origin, ip(from), now);
        issued.unwrap().bits
    };
    // `slow_at` is 3: each address is new, only the list adds up
    assert_eq!(bits("5.0.0.1", T), 12);
    assert_eq!(bits("5.0.0.2", T), 12);
    assert_eq!(bits("5.0.0.3", T), 14, "third challenge from the list");
    assert_eq!(bits("5.0.0.4", T), 14);
    // an unlisted visitor pays nothing for it
    assert_eq!(bits("198.51.100.1", T), 10);
    // a new window starts from zero
    assert_eq!(bits("5.0.0.5", T + 300_000), 12);
    guard.flush().unwrap();
    assert_eq!(store.sum("signup", "tor_slowed"), 2);
}

#[test]
fn a_switched_off_integration_never_rejects_a_visitor() {
    let store = HostStore::default();
    let guard = guard_with(&store);
    let origin = Some("https://quiet.example.org");
    for _ in 0..3 {
        let issued = guard
            .challenge(&request("sk_quiet"), origin, ip("198.51.100.1"), T)
            .unwrap();
        assert_eq!((issued.bits, issued.min_age_ms), (10, 0));
    }

    // the operator's server may ask without a token; the answer says that nothing was checked
    let ok = guard
        .verify("secret-of-the-quiet-form", "", "signup", T)
        .unwrap();
    assert_eq!(
        (ok.hostname.as_str(), ok.action.as_str()),
        ("quiet.example.org", "signup")
    );
    assert!(!ok.checked);
    guard.flush().unwrap();
    assert_eq!(store.sum("quiet", "unchecked"), 1);
    assert_eq!(
        guard.health(|_| (false, false)),
        BTreeMap::from([("signup".into(), "ok"), ("quiet".into(), "off")])
    );

    // every other secret is checked as usual
    assert_eq!(
        guard.verify(SECRET, "", "signup", T).unwrap_err(),
        Reason::BadSignature
    );
}

#[test]
fn a_shared_secret_does_not_open_a_switched_on_integration() {
    let integrations = settings::load(CONFIG, &[IpList::Tor]).unwrap();
    let settings = Settings::new(integrations, |_, _| Ok(SECRET.into())).unwrap();
    let key = SigningKey::new(&[7; 32]).unwrap();
    let guard = Guard::new(key, settings, &[IpList::Tor], Box::<HostStore>::default());

    // without a token nobody knows which integration is meant: checked as usual
    assert_eq!(
        guard.verify(SECRET, "", "signup", T).unwrap_err(),
        Reason::BadSignature
    );
    let checked = solve(
        &guard,
        "sk_signup",
        "https://www.example.org",
        "198.51.100.7",
    );
    assert!(
        guard
            .verify(SECRET, &checked, "signup", T + 3000)
            .unwrap()
            .checked
    );
    // a genuine token of the switched-off integration says which one is asked for
    let off = solve(
        &guard,
        "sk_quiet",
        "https://quiet.example.org",
        "198.51.100.7",
    );
    assert!(
        !guard
            .verify(SECRET, &off, "signup", T + 3000)
            .unwrap()
            .checked
    );
}

#[test]
fn one_computation_yields_at_most_one_acceptance() {
    let guard = guard();
    let from = ip("198.51.100.7");
    let c = guard
        .challenge(
            &request("sk_signup"),
            Some("https://www.example.org"),
            from,
            T,
        )
        .unwrap();
    let nonce = (0..)
        .find(|&n| verification::leading_zero_bits(&c.challenge, n) >= u32::from(c.bits))
        .unwrap();
    let early = guard.solve(&c.challenge, nonce, from, T + 2000).unwrap();
    let late = guard.solve(&c.challenge, nonce, from, T + 299_000).unwrap();
    assert_ne!(early, late);
    assert!(guard.verify(SECRET, &early, "signup", T + 3000).is_ok());
    assert_eq!(
        guard
            .verify(SECRET, &late, "signup", T + 400_000)
            .unwrap_err(),
        Reason::Used
    );
}

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;

#[test]
fn statistics_with_history_come_from_the_core() {
    let store = HostStore::default();
    let guard = guard_with(&store);
    let token = solve(
        &guard,
        "sk_signup",
        "https://www.example.org",
        "198.51.100.7",
    );
    guard.verify(SECRET, &token, "signup", T + 3000).unwrap();
    guard
        .verify(SECRET, &token, "signup", T + 3000)
        .unwrap_err();
    guard.verify(SECRET, "", "signup", T + HOUR).unwrap_err();
    guard
        .verify("secret-of-the-quiet-form", "", "signup", T)
        .unwrap();

    // the core flushes before it reads, so nothing counted is missing
    let all = guard
        .statistics(&StatisticsQuery::default(), T + 2 * HOUR)
        .unwrap();
    assert_eq!(all.resolution, Resolution::Hour);
    assert_eq!(all.to, T + 2 * HOUR + 1);
    assert_eq!(all.from, (T + 2 * HOUR - DAY) - (T + 2 * HOUR - DAY) % HOUR);
    let signup = &all.integrations["signup"];
    assert_eq!((signup.passed, signup.rejected), (1, 2));
    assert_eq!(signup.totals["used"], 1);
    assert_eq!(signup.totals["bad_signature"], 1);
    assert_eq!(signup.active, Some(true));
    // every name that appears comes with its text, so a screen never shows a code
    for name in all.integrations.values().flat_map(|i| i.totals.keys()) {
        assert!(all.names.contains_key(name.as_str()), "{name}");
    }
    assert_eq!(all.names["used"].text_de, "Schon benutzt");
    let hours: Vec<_> = signup
        .series
        .iter()
        .map(|s| (s.time, s.passed, s.rejected))
        .collect();
    let hour = T - T % HOUR;
    assert_eq!(hours, [(hour, 1, 1), (hour + HOUR, 0, 1)]);
    // a switched-off way lets everybody pass and says so
    let quiet = &all.integrations["quiet"];
    assert_eq!(
        (quiet.passed, quiet.rejected, quiet.active),
        (1, 0, Some(false))
    );

    let days = StatisticsQuery {
        integration: Some("signup".into()),
        resolution: Some(Resolution::Day),
        ..StatisticsQuery::default()
    };
    let by_day = guard.statistics(&days, T + 2 * HOUR).unwrap();
    assert_eq!(by_day.integrations.len(), 1);
    assert_eq!(by_day.integrations["signup"].series.len(), 1);
    assert_eq!(by_day.integrations["signup"].series[0].rejected, 2);

    // hours are kept 14 days, days 13 months
    guard.prune(T + 15 * DAY).unwrap();
    let wide = |resolution| StatisticsQuery {
        from: Some(0),
        resolution: Some(resolution),
        ..StatisticsQuery::default()
    };
    let later = guard
        .statistics(&wide(Resolution::Hour), T + 15 * DAY)
        .unwrap();
    assert!(later.integrations["signup"].series.is_empty());
    let later = guard
        .statistics(&wide(Resolution::Day), T + 15 * DAY)
        .unwrap();
    assert_eq!(later.integrations["signup"].rejected, 2);
    guard.prune(T + 398 * DAY).unwrap();
    let later = guard
        .statistics(&wide(Resolution::Day), T + 398 * DAY)
        .unwrap();
    assert_eq!(later.integrations["signup"].rejected, 0);

    let nobody = StatisticsQuery {
        integration: Some("nobody".into()),
        ..StatisticsQuery::default()
    };
    assert_eq!(
        guard.statistics(&nobody, T).unwrap_err(),
        StatisticsError::UnknownIntegration("nobody".into())
    );
}

#[test]
fn the_browser_answers_come_from_the_core() {
    let guard = guard();
    let origin = Some("https://www.example.org");
    let ask = |body: &str, origin| {
        guard.browser_challenge(body.as_bytes(), origin, ip("198.51.100.7"), T)
    };

    let issued = ask(r#"{"sitekey": "sk_signup", "action": "signup"}"#, origin);
    assert_eq!(issued.status, 200);
    let body: serde_json::Value = serde_json::from_str(&issued.body).unwrap();
    assert_eq!(
        (body["bits"].as_u64(), body["min_age_ms"].as_u64()),
        (Some(10), Some(1500))
    );
    let challenge = body["challenge"].as_str().unwrap();
    let nonce = (0..)
        .find(|&n| verification::leading_zero_bits(challenge, n) >= 10)
        .unwrap();
    let solved = guard.browser_solve(
        format!(r#"{{"challenge": "{challenge}", "nonce": {nonce}}}"#).as_bytes(),
        ip("198.51.100.7"),
        T + 2000,
    );
    assert_eq!(solved.status, 200);
    let token: serde_json::Value = serde_json::from_str(&solved.body).unwrap();
    assert!(
        guard
            .verify(SECRET, token["token"].as_str().unwrap(), "signup", T + 3000)
            .is_ok()
    );

    let reason = |a: verification::BrowserAnswer| (a.status, a.body);
    let code = |c: &str| format!(r#"{{"reason":"{c}"}}"#);
    assert_eq!(reason(ask("no json", origin)), (400, code("bad_request")));
    assert_eq!(
        reason(ask(r#"{"sitekey": "sk_nobody", "action": "a"}"#, origin)),
        (400, code("bad_sitekey"))
    );
    assert_eq!(
        reason(ask(
            r#"{"sitekey": "sk_signup", "action": "a"}"#,
            Some("https://evil.example")
        )),
        (403, code("bad_origin"))
    );
    assert_eq!(
        reason(guard.browser_solve(b"{}", ip("198.51.100.7"), T)),
        (400, code("bad_request"))
    );
    ask(r#"{"sitekey": "sk_signup", "action": "a"}"#, origin);
    ask(r#"{"sitekey": "sk_signup", "action": "a"}"#, origin);
    // far beyond every threshold of the rate: a harder challenge, never a refusal
    for _ in 0..1000 {
        assert_eq!(
            ask(r#"{"sitekey": "sk_signup", "action": "a"}"#, origin).status,
            200
        );
    }
}

#[test]
fn a_solution_turned_away_counts_as_rejected() {
    let store = HostStore::default();
    let guard = guard_with(&store);
    let ip = "198.51.100.7".parse().unwrap();
    let request = Request {
        sitekey: "sk_signup",
        action: "signup",
        automation: false,
        form: "",
        retry: false,
    };
    let issued = guard
        .challenge(&request, Some("https://www.example.org"), ip, T)
        .unwrap();
    assert!(issued.min_age_ms > 0);
    let nonce = (0..)
        .find(|n| verification::leading_zero_bits(&issued.challenge, *n) >= u32::from(issued.bits))
        .unwrap();
    guard.solve(&issued.challenge, nonce, ip, T).unwrap_err();

    let all = guard
        .statistics(&StatisticsQuery::default(), T + 1000)
        .unwrap();
    let signup = &all.integrations["signup"];
    assert_eq!(signup.totals["too_early"], 1);
    assert_eq!((signup.passed, signup.rejected), (0, 1));
}

/// The bits of the last of `requests` challenges from one address.
fn bits_after(config: &str, requests: u32) -> u8 {
    let integrations = settings::load(config, &[]).unwrap();
    let settings = Settings::new(integrations, |_, _| Ok(SECRET.into())).unwrap();
    let key = SigningKey::new(&[7; 32]).unwrap();
    let guard = Guard::new(key, settings, &[], Box::new(HostStore::default()));
    let request = Request {
        automation: true,
        form: "",
        retry: false,
        ..request("sk_signup")
    };
    let origin = Some("https://www.example.org");
    let mut bits = 0;
    for _ in 0..requests {
        let issued = guard.challenge(&request, origin, ip("192.0.2.7"), T);
        bits = issued.unwrap().bits;
    }
    bits
}

/// A native program computes four times as much as with 16 bits, and no surcharge makes a
/// challenge harder than the hardest one a visitor could get from the rate before.
#[test]
fn built_in_difficulty_is_18_bits_and_surcharges_stop_at_22() {
    let signup = "[integration.signup]\nsitekey = \"sk_signup\"\nsecret_file = \"x\"\n\
                  hosts = [\"www.example.org\"]\n";
    assert_eq!(bits_after(signup, 1), 18);
    assert_eq!(bits_after(signup, 128), 22);
    let raise = "automation = { mode = \"raise\", extra_bits = 6 }\n";
    assert_eq!(bits_after(&format!("{signup}{raise}"), 128), 22);
    // an operator who chose a base of 22 or less never gets more than 22
    let heavy = format!("{signup}{raise}pow = {{ bits = 21 }}\n");
    assert_eq!(bits_after(&heavy, 1), 22);
}
