//! Rejections broken down by website, form and step, as a host system asks for them. Invented
//! values only.

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use verification::settings;
use verification::{
    Count, DAY_MS, Guard, Reason, RejectedCount, RejectionQuery, RejectionStep, Resolution,
    Settings, SigningKey, StatisticsQuery, Store, Submission,
};

const T: u64 = 1_800_000_000_000;
const SECRET: &str = "secret-of-the-signup-form";
const OWN: &str = "https://www.example.org";

const CONFIG: &str = r#"
[defaults]
pow = { bits = 10 }
rate = { mode = "off" }

[integration.signup]
sitekey = "sk_signup"
secret_file = "unused-by-the-host"
hosts = ["www.example.org"]
"#;

/// A host system with its own tables.
#[derive(Default, Clone)]
struct Host {
    used: Arc<Mutex<HashSet<String>>>,
    counts: Arc<Mutex<Vec<Count>>>,
    rows: Arc<Mutex<Vec<RejectedCount>>>,
    broken: Arc<AtomicBool>,
}

impl Store for Host {
    fn consume(&self, id: &str, _challenge: u64, _until: u64, _now: u64) -> Result<(), Reason> {
        if self.used.lock().unwrap().insert(id.into()) {
            Ok(())
        } else {
            Err(Reason::Used)
        }
    }

    fn add(&self, counts: &[Count]) -> Result<(), String> {
        self.counts.lock().unwrap().extend_from_slice(counts);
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

    /// Adds up what has the same key, as a database row would.
    fn add_rejections(&self, rows: &[RejectedCount]) -> Result<(), String> {
        if self.broken.load(Ordering::SeqCst) {
            return Err("the database is away".into());
        }
        let mut kept = self.rows.lock().unwrap();
        for r in rows {
            let same = |k: &&mut RejectedCount| {
                (
                    &k.integration,
                    k.day,
                    &k.hostname,
                    &k.form,
                    k.step,
                    &k.reason,
                ) == (
                    &r.integration,
                    r.day,
                    &r.hostname,
                    &r.form,
                    r.step,
                    &r.reason,
                )
            };
            match kept.iter_mut().find(same) {
                Some(k) => k.count += r.count,
                None => kept.push(r.clone()),
            }
        }
        Ok(())
    }

    fn rejections(&self, from_ms: u64, to_ms: u64) -> Result<Vec<RejectedCount>, String> {
        let kept = self.rows.lock().unwrap();
        let wanted = |r: &&RejectedCount| (from_ms..to_ms).contains(&r.day);
        Ok(kept.iter().filter(wanted).cloned().collect())
    }

    fn forget_rejections(&self, before_ms: u64) -> Result<(), String> {
        self.rows.lock().unwrap().retain(|r| r.day >= before_ms);
        Ok(())
    }
}

fn guard_with(host: &Host) -> Guard {
    let integrations = settings::load(CONFIG, &[]).unwrap();
    let settings = Settings::new(integrations, |_, _| Ok(SECRET.into())).unwrap();
    let key = SigningKey::new(&[7; 32]).unwrap();
    Guard::new(key, settings, &[], Box::new(host.clone()))
}

fn ip() -> IpAddr {
    "198.51.100.7".parse().unwrap()
}

/// The widget's first request; the status and the JSON answer.
fn challenge(g: &Guard, origin: Option<&str>, extra: Value, now: u64) -> (u16, Value) {
    let mut body = json!({"sitekey": "sk_signup", "action": "signup"});
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let a = g.browser_challenge(body.to_string().as_bytes(), origin, ip(), now);
    (a.status, serde_json::from_str(&a.body).unwrap())
}

/// The widget's second request, `after` milliseconds after the task was issued.
fn solve(g: &Guard, task: &Value, extra: Value, now: u64) -> (u16, Value) {
    let text = task["challenge"].as_str().unwrap();
    let bits = task["bits"].as_u64().unwrap();
    let nonce = (0..)
        .find(|&n| u64::from(verification::leading_zero_bits(text, n)) >= bits)
        .unwrap();
    let mut body = json!({"challenge": text, "nonce": nonce});
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let a = g.browser_solve(body.to_string().as_bytes(), ip(), now);
    (a.status, serde_json::from_str(&a.body).unwrap())
}

fn token(g: &Guard, form: &str) -> String {
    let (status, task) = challenge(g, Some(OWN), json!({"form": form}), T);
    assert_eq!(status, 200);
    let (status, answer) = solve(g, &task, json!({}), T + 2000);
    assert_eq!(status, 200);
    answer["token"].as_str().unwrap().into()
}

/// (hostname, form, step, reason) → count, over all days asked for.
type Seen = BTreeMap<(String, String, &'static str, String), u64>;

fn seen(g: &Guard, now: u64) -> Seen {
    let query = RejectionQuery {
        from: Some(0),
        ..RejectionQuery::default()
    };
    let mut out = Seen::new();
    for r in g.rejections(&query, now).unwrap().rows {
        assert_eq!(r.integration, "signup");
        assert_eq!(r.day % DAY_MS, 0);
        let step = match r.step {
            RejectionStep::Check => "check",
            RejectionStep::Submit => "submit",
        };
        *out.entry((r.hostname, r.form, step, r.reason)).or_default() += r.count;
    }
    out
}

fn key(
    host: &str,
    form: &str,
    step: &'static str,
    reason: &str,
) -> (String, String, &'static str, String) {
    (host.into(), form.into(), step, reason.into())
}

/// Passed and rejected as the statistics show them.
fn rejected_total(g: &Guard, now: u64) -> u64 {
    let query = StatisticsQuery {
        from: Some(0),
        resolution: Some(Resolution::Day),
        ..StatisticsQuery::default()
    };
    g.statistics(&query, now).unwrap().integrations["signup"].rejected
}

#[test]
fn a_host_system_gets_the_daily_numbers_per_website_form_and_step() {
    let g = guard_with(&Host::default());
    // a check is started on somebody else's page
    let foreign = Some("https://copy.example.net:8443");
    assert_eq!(challenge(&g, foreign, json!({"form": "footer"}), T).0, 403);
    // solved too early on the own page
    let (_, task) = challenge(&g, Some(OWN), json!({"form": "popup"}), T);
    assert_eq!(solve(&g, &task, json!({}), T + 1).0, 400);
    // submitted twice
    let t = token(&g, "footer");
    let first = g.verify(SECRET, &t, "signup", T + 3000).unwrap();
    assert_eq!(first.form, "footer");
    assert_eq!(
        g.verify(SECRET, &t, "signup", T + 3000).unwrap_err(),
        Reason::Used
    );

    let expected: Seen = [
        (key("copy.example.net", "footer", "check", "bad_origin"), 1),
        (key("www.example.org", "popup", "check", "too_early"), 1),
        (key("www.example.org", "footer", "submit", "used"), 1),
    ]
    .into();
    assert_eq!(seen(&g, T + 4000), expected);
    assert_eq!(rejected_total(&g, T + 4000), 3);
    // the texts for people come along
    let all = g.rejections(&RejectionQuery::default(), T + 4000).unwrap();
    assert_eq!(all.names["used"].text_de, "Schon benutzt");
    let shown = serde_json::to_value(&all.rows[0]).unwrap();
    let fields: Vec<&String> = shown.as_object().unwrap().keys().collect();
    assert_eq!(
        fields,
        [
            "count",
            "day",
            "form",
            "hostname",
            "integration",
            "reason",
            "step"
        ]
    );
}

#[test]
fn a_submission_without_a_token_takes_what_the_host_saw() {
    let g = guard_with(&Host::default());
    assert!(g.verify(SECRET, "", "signup", T).is_err());
    let from = Submission {
        origin: Some("https://copy.example.net"),
        form: Some("footer"),
    };
    assert!(g.verify_from(SECRET, "made-up", "signup", from, T).is_err());
    // a genuine token says it itself
    let t = token(&g, "popup");
    assert!(
        g.verify_from(SECRET, &t, "other-action", from, T + 3000)
            .is_err()
    );
    let expected: Seen = [
        (key("", "", "submit", "bad_signature"), 1),
        (
            key("copy.example.net", "footer", "submit", "bad_signature"),
            1,
        ),
        (key("www.example.org", "popup", "submit", "wrong_action"), 1),
    ]
    .into();
    assert_eq!(seen(&g, T + 4000), expected);
}

#[test]
fn automatic_repetitions_count_once() {
    let host = Host::default();
    let g = guard_with(&host);
    let foreign = Some("https://copy.example.net");
    challenge(&g, foreign, json!({}), T);
    for after in [2_000, 7_000, 22_000] {
        let (status, _) = challenge(&g, foreign, json!({"retry": true}), T + after);
        assert_eq!(
            status, 403,
            "a repetition is refused like the first attempt"
        );
    }
    let (_, task) = challenge(&g, Some(OWN), json!({}), T);
    assert_eq!(solve(&g, &task, json!({}), T + 1).0, 400);
    assert_eq!(solve(&g, &task, json!({"retry": true}), T + 1).0, 400);

    let expected: Seen = [
        (key("copy.example.net", "", "check", "bad_origin"), 1),
        (key("www.example.org", "", "check", "too_early"), 1),
    ]
    .into();
    assert_eq!(seen(&g, T + 30_000), expected);
    assert_eq!(rejected_total(&g, T + 30_000), 2);
    let repeated: u64 = host
        .counts
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.name == "retry" && c.resolution == Resolution::Day)
        .map(|c| c.count)
        .sum();
    assert_eq!(repeated, 4, "nothing disappears");
}

#[test]
fn what_comes_from_outside_is_text_with_limits() {
    let g = guard_with(&Host::default());
    let long = format!("https://{}.example.net", "a".repeat(101));
    let odd = [
        long.as_str(),
        "https://<script>alert(1)</script>",
        "https://example.net/private/page?mail=alex@example.org",
        "https://alex@example.org",
        "https://192.0.2.9",
        "https://[2001:db8::9]:8443",
    ];
    for origin in odd {
        challenge(&g, Some(origin), json!({}), T);
    }
    // no web page at all
    for origin in [None, Some("null"), Some("file://"), Some("https://")] {
        challenge(&g, origin, json!({}), T);
    }
    let expected: Seen = [
        (key("*", "", "check", "bad_origin"), 6),
        (key("", "", "check", "bad_origin"), 4),
    ]
    .into();
    assert_eq!(seen(&g, T), expected);

    // a form id is short and plain, anything else is no id at all; the check still works
    let g = guard_with(&Host::default());
    let forms = ["alex@example.org", "a b", &"f".repeat(41), "<b>"];
    for form in forms {
        let t = token(&g, form);
        assert_eq!(g.verify(SECRET, &t, "signup", T + 3000).unwrap().form, "");
    }
    let t = token(&g, &"F_-9".repeat(10));
    assert_eq!(
        g.verify(SECRET, &t, "signup", T + 3000).unwrap().form.len(),
        40
    );
    // a value of the wrong type does not break an embed
    assert_eq!(challenge(&g, Some(OWN), json!({"form": null}), T).0, 200);
}

#[test]
fn websites_and_forms_per_day_are_limited_the_rest_is_other() {
    let host = Host::default();
    let g = guard_with(&host);
    let attempt = |n: u64, now: u64| {
        let origin = format!("https://h{n:03}.example.net");
        challenge(&g, Some(&origin), json!({}), now);
    };
    for n in 0..30 {
        attempt(n, T);
    }
    g.flush().unwrap();
    for n in 0..60 {
        attempt(n, T + 60_000);
    }
    let rows = seen(&g, T + 60_000);
    let named = rows.keys().filter(|k| k.0 != "*").count();
    assert_eq!(named, 50, "also across several writes");
    assert_eq!(rows[&key("*", "", "check", "bad_origin")], 10);
    assert_eq!(rows.values().sum::<u64>(), 90);
    assert_eq!(rows[&key("h000.example.net", "", "check", "bad_origin")], 2);

    // a new day starts afresh
    attempt(999, T + DAY_MS);
    let rows = seen(&g, T + DAY_MS);
    assert_eq!(rows[&key("h999.example.net", "", "check", "bad_origin")], 1);

    let g = guard_with(&Host::default());
    for n in 0..25 {
        let form = format!("form-{n:02}");
        challenge(
            &g,
            Some("https://copy.example.net"),
            json!({"form": form}),
            T,
        );
    }
    let rows = seen(&g, T);
    assert_eq!(rows.keys().filter(|k| k.1 != "*").count(), 20);
    assert_eq!(
        rows[&key("copy.example.net", "*", "check", "bad_origin")],
        5
    );
}

#[test]
fn a_flood_of_invented_websites_stays_small_in_memory_and_keeps_the_sum() {
    let host = Host::default();
    let g = guard_with(&host);
    for n in 0..5_000 {
        let origin = format!("https://h{n}.example.net");
        challenge(&g, Some(&origin), json!({"form": "footer"}), T);
    }
    let rows = seen(&g, T);
    assert_eq!(rows.values().sum::<u64>(), 5_000);
    assert!(rows.len() <= 52, "{}", rows.len());
}

#[test]
fn a_store_that_is_away_loses_nothing() {
    let host = Host::default();
    let g = guard_with(&host);
    challenge(&g, Some("https://copy.example.net"), json!({}), T);
    host.broken.store(true, Ordering::SeqCst);
    assert!(g.flush().is_err());
    challenge(&g, Some("https://copy.example.net"), json!({}), T);
    host.broken.store(false, Ordering::SeqCst);
    assert_eq!(
        seen(&g, T),
        [(key("copy.example.net", "", "check", "bad_origin"), 2)].into()
    );
    assert_eq!(
        rejected_total(&g, T),
        2,
        "the other numbers are not added twice"
    );
}

#[test]
fn the_numbers_are_kept_as_long_as_the_daily_statistics() {
    let host = Host::default();
    let g = guard_with(&host);
    challenge(&g, Some("https://copy.example.net"), json!({}), T);
    g.flush().unwrap();
    g.prune(T + 395 * DAY_MS).unwrap();
    assert_eq!(host.rows.lock().unwrap().len(), 1);
    g.prune(T + 397 * DAY_MS).unwrap();
    assert!(host.rows.lock().unwrap().is_empty());
}

#[test]
fn a_query_names_one_integration_and_a_span() {
    let g = guard_with(&Host::default());
    challenge(&g, Some("https://copy.example.net"), json!({}), T);
    let ask = |integration: Option<&str>, from, to| {
        let query = RejectionQuery {
            integration: integration.map(String::from),
            from,
            to,
        };
        g.rejections(&query, T).map(|r| r.rows.len())
    };
    assert_eq!(ask(Some("signup"), None, None), Ok(1));
    assert_eq!(ask(None, Some(T + DAY_MS), None), Ok(0));
    assert_eq!(ask(None, Some(0), Some(T - DAY_MS)), Ok(0));
    assert!(ask(Some("nothing"), None, None).is_err());
}
