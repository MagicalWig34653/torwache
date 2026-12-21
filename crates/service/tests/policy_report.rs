//! Exercise the real service with a private database and a controlled clock.
//! No listening socket, forwarded headers, remote list sources or outbound requests.
#![cfg(any(target_os = "linux", target_os = "macos"))]

mod common;

use common::*;
use rustix::time::{ClockId, clock_gettime};
use serde_json::{Value, json};
use service::Rejection;
use std::collections::BTreeMap;
use verification::Reason;
use verification::settings::IpList;

const CONFIGURATION: &str = r#"
[integration.contact]
sitekey = "sk_contact_0001"
secret_file = "{dir}/contact_secret"
hosts = ["www.example.org"]
"#;
const STRICT: &str = r#"
pow = { bits = 17 }
automation = { mode = "raise" }
ip_lists = { tor = "raise", spamhaus_drop = "raise", datacenter = "raise" }
"#;

fn cpu_ns() -> i64 {
    let time = clock_gettime(ClockId::ThreadCPUTime);
    time.tv_sec * 1_000_000_000 + i64::from(time.tv_nsec as i32)
}

#[derive(Default)]
struct Samples(BTreeMap<&'static str, Value>);

impl Samples {
    fn record<R>(
        &mut self,
        name: &'static str,
        outcome: &str,
        bits: u8,
        check: impl FnOnce() -> R,
    ) -> R {
        let start = cpu_ns();
        let result = check();
        let ms = (cpu_ns() - start) as f64 / 1e6;
        let row = self.0.entry(name).or_insert_with(|| {
            json!({
                "name":name, "outcome":outcome, "bits":bits, "cpuMs":[]
            })
        });
        row["cpuMs"].as_array_mut().unwrap().push(json!(ms));
        result
    }
}

fn profile(strict: bool) -> Vec<Value> {
    let config = format!("{CONFIGURATION}{}", if strict { STRICT } else { "" });
    let env = Env::new(&config);
    let s = env.service_with_lists(T);
    let base = if strict { 17 } else { 16 };
    // These are entries in local test data, never network destinations.
    let lists = [
        (IpList::Tor, "tor", 300, "8.8.8.8"),
        (IpList::Datacenter, "datacenter", 5000, "1.1.1.1"),
        (IpList::SpamhausDrop, "spamhaus_drop", 600, "9.9.9.9"),
    ];
    for (list, _, size, address) in lists {
        s.update_list(list, &[list_of(size, &[address])], T)
            .unwrap();
    }
    let mut samples = Samples::default();
    for round in 0..3 {
        let now = T + round * 360_000;
        let token = token(&s, now);
        let at = now + 2000;
        // Test a valid token against a mismatched binding, then use it exactly once.
        for (name, value, secret, action, reason) in [
            (
                "missing",
                "",
                SECRET_CONTACT,
                "contact",
                Reason::BadSignature,
            ),
            (
                "action",
                token.as_str(),
                SECRET_CONTACT,
                "signup",
                Reason::WrongAction,
            ),
            (
                "site",
                token.as_str(),
                SECRET_PARTNER,
                "contact",
                Reason::BadSecret,
            ),
        ] {
            let verdict = samples.record(name, reason.code(), 0, || {
                s.verify(secret, value, action, at)
            });
            assert_eq!(verdict.unwrap_err(), reason);
        }
        let verify = || s.verify(SECRET_CONTACT, &token, "contact", at);
        assert!(
            samples
                .record("control", "accepted", 0, verify)
                .unwrap()
                .checked
        );
        assert_eq!(
            samples.record("duplicate", "used", 0, verify).unwrap_err(),
            Reason::Used
        );

        // A fixed test input checks the age gate, independent of proof validity.
        let address = "192.0.2.1";
        let task = contact(&s, address, false, at).unwrap();
        assert_eq!(task.min_age_ms, 1500);
        let early = samples.record("early", "too_early", 0, || {
            s.solve(&task.challenge, 0, ip(address), at + 1499)
        });
        assert_eq!(early.unwrap_err(), Reason::TooEarly);

        for (_, name, _, address) in lists {
            let expected = if strict { base + 2 } else { base };
            let mode = if strict { "raise" } else { "count" };
            let task = samples.record(name, mode, expected, || contact(&s, address, false, at));
            assert_eq!(task.unwrap().bits, expected);
        }

        // Advance the rate counter in memory. No form submissions or network traffic.
        let next = || contact(&s, "192.0.2.2", false, at);
        for n in 1..128 {
            let value = if n == 40 {
                samples.record("rate_raise", "raise", base + 2, next)
            } else {
                next()
            };
            assert_eq!(value.unwrap().bits, if n < 40 { base } else { base + 2 });
        }
        assert!(matches!(
            samples.record("rate_limit", "rate_limited", 0, next),
            Err(Rejection::Rate { retry_after_s: 300 })
        ));
        assert_eq!(contact(&s, "192.0.2.3", false, at).unwrap().bits, base);
    }
    for (_, name, _, _) in lists {
        assert_eq!(counted(&s, "contact", &format!("{name}_hit")), 3);
        assert_eq!(
            counted(&s, "contact", &format!("{name}_raised")),
            if strict { 3 } else { 0 }
        );
    }
    samples.0.into_values().collect()
}

#[test]
fn local_decisions_match_both_profiles() {
    let standard = profile(false);
    let strict = profile(true);
    assert_eq!(standard.len(), 11);
    assert_eq!(strict.len(), standard.len());
    if let Some(path) = std::env::var_os("TORWACHE_TEST_REPORT") {
        let data = json!({"standard":standard, "strict":strict});
        std::fs::write(path, serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    }
}
