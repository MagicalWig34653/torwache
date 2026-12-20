//! The core as a host system uses it: settings, a store of its own and a clock. No network, no
//! files.

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;
use std::sync::Mutex;

use verification::settings::{self, IpList};
use verification::{Guard, Reason, Rejection, Request, Settings, SigningKey, Store};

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
rate = { raise_at = 2, reject_at = 3 }

[integration.quiet]
active = "off"
sitekey = "sk_quiet"
secret_file = "unused-by-the-host"
hosts = ["quiet.example.org"]
rate = { raise_at = 1, reject_at = 1 }
"#;

#[derive(Default)]
struct HostStore(Mutex<HashSet<String>>);

impl Store for HostStore {
    fn consume(&self, id: &str, _challenge: u64, _until: u64, _now: u64) -> Result<(), Reason> {
        if self.0.lock().unwrap().insert(id.into()) {
            Ok(())
        } else {
            Err(Reason::Used)
        }
    }
}

fn guard() -> Guard {
    let integrations = settings::load(CONFIG, &[IpList::Tor]).unwrap();
    let settings = Settings::new(integrations, |name, _| {
        Ok(match name {
            "signup" => SECRET.into(),
            _ => b"secret-of-the-quiet-form".to_vec(),
        })
    })
    .unwrap();
    let key = SigningKey::new(&[7; 32]).unwrap();
    Guard::new(key, settings, &[IpList::Tor], Box::<HostStore>::default())
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn request(sitekey: &str) -> Request<'_> {
    Request {
        sitekey,
        action: "signup",
        automation: false,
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
    let guard = guard();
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

    let counters = guard.counters();
    let of = |name: &str| counters["signup"].get(name).copied().unwrap_or(0);
    assert_eq!(
        (of("challenge"), of("solved"), of("ok"), of("used")),
        (1, 1, 1, 1)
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
    assert!(matches!(from("198.51.100.1"), Err(Rejection::Rate { .. })));
}

#[test]
fn a_switched_off_integration_never_rejects_a_visitor() {
    let guard = guard();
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
    assert_eq!(guard.counters()["quiet"]["unchecked"], 1);
    assert_eq!(
        guard.health(),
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
