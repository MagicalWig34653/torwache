//! Bot classes against the real program: complete signups over HTTP on loopback.
//! The target is always the process started here. Visitor addresses exist only as
//! `X-Forwarded-For` of a trusted local proxy, and the IP lists hold synthetic entries.
#![cfg(any(target_os = "linux", target_os = "macos"))]

mod common;

use std::collections::BTreeMap;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::program::*;
use common::*;
use rustix::time::{ClockId, clock_gettime};
use serde_json::{Value, json};

const MIN_AGE: Duration = Duration::from_millis(1550);
/// Name and first octet of the synthetic entries, with the smallest size that passes the checks.
const LISTS: [(&str, u8, u32); 3] = [
    ("tor", 5, 300),
    ("datacenter", 23, 5000),
    ("spamhaus_drop", 45, 600),
];
/// Fresh copies are on disk, so this source is never contacted; the port is closed anyway.
const NO_SOURCE: &str = "http://127.0.0.1:9/";

/// The release build measures the real difficulty, a debug build only the decisions.
fn config(strict: bool) -> (String, u8) {
    let bits = match (cfg!(debug_assertions), strict) {
        (true, false) => 10,
        (true, true) => 11,
        (false, false) => 16,
        (false, true) => 17,
    };
    // the standard profile of the release build writes down no setting at all
    let pow = if bits == 16 {
        String::new()
    } else {
        format!("pow = {{ bits = {bits} }}\n")
    };
    let raise = if strict {
        "automation = { mode = \"raise\" }\n\
         ip_lists = { tor = \"raise\", spamhaus_drop = \"raise\", datacenter = \"raise\" }\n"
    } else {
        ""
    };
    let text = format!(
        "[integration.contact]\nsitekey = \"sk_contact_0001\"\n\
         secret_file = \"{{dir}}/contact_secret\"\nhosts = [\"www.example.org\"]\n{pow}{raise}\n\
         [integration.partner]\nsitekey = \"sk_partner_0002\"\n\
         secret_file = \"{{dir}}/partner_secret\"\nhosts = [\"partner.example.org\"]\n"
    );
    (text, bits)
}

fn cpu_ms() -> f64 {
    let time = clock_gettime(ClockId::ThreadCPUTime);
    time.tv_sec as f64 * 1e3 + time.tv_nsec as f64 / 1e6
}

/// What became of all attempts of one class.
#[derive(Default)]
struct Row {
    attempts: u32,
    accepted: u32,
    bits: Vec<u64>,
    cpu_ms: f64,
    reasons: BTreeMap<String, u32>,
}

impl Row {
    fn refuse(&mut self, reply: &Reply) {
        let reason = reply.json()["reason"].as_str().unwrap().to_string();
        *self.reasons.entry(reason).or_default() += 1;
    }

    fn submit(&mut self, p: &Program, token: &str, secret: &str, action: &str) {
        self.attempts += 1;
        let body = json!({"secret": secret, "token": token, "action": action});
        let reply = send(p.api, "POST", "/v1/verify", &[], &body.to_string());
        if reply.json()["success"] == true {
            self.accepted += 1;
        } else {
            self.refuse(&reply);
        }
    }

    /// Asks for one challenge and solves it without a browser. It never reports automation.
    fn work(&mut self, p: &Program, from: &str) -> Option<Solved> {
        let reply = p.challenge(Some(from));
        let since = Instant::now();
        if reply.status != 200 {
            self.attempts += 1;
            self.refuse(&reply);
            return None;
        }
        let task = reply.json();
        let bits = task["bits"].as_u64().unwrap();
        let challenge = task["challenge"].as_str().unwrap().to_string();
        let before = cpu_ms();
        let nonce = compute(&challenge, bits as u8);
        self.cpu_ms += cpu_ms() - before;
        self.bits.push(bits);
        Some(Solved {
            from: from.into(),
            body: json!({"challenge": challenge, "nonce": nonce}).to_string(),
            since,
        })
    }

    fn json(&self, name: &str) -> Value {
        json!({
            "name": name, "attempts": self.attempts, "accepted": self.accepted,
            "bits": [self.bits.iter().min(), self.bits.iter().max()],
            // per accepted signup, including work on attempts that failed; else the total
            "cpuMs": self.cpu_ms / f64::from(self.accepted.max(1)),
            "reasons": self.reasons,
        })
    }
}

struct Solved {
    from: String,
    body: String,
    since: Instant,
}

impl Solved {
    fn send(&self, p: &Program) -> Reply {
        let headers = [("Origin", ORIGIN_CONTACT), ("X-Forwarded-For", &self.from)];
        send(p.api, "POST", "/v1/solve", &headers, &self.body)
    }

    fn token(&self, p: &Program, age: Duration) -> String {
        sleep(age.saturating_sub(self.since.elapsed()));
        let reply = self.send(p);
        assert_eq!(reply.status, 200, "{}", reply.text);
        reply.json()["token"].as_str().unwrap().into()
    }
}

/// Complete signups, one per address; `age` is how long number n takes from open to submit.
fn signups(p: &Program, from: &[String], age: impl Fn(u32) -> Duration) -> Row {
    let mut row = Row::default();
    let solved: Vec<_> = from.iter().filter_map(|ip| row.work(p, ip)).collect();
    for (n, s) in solved.iter().enumerate() {
        let token = s.token(p, age(n as u32));
        row.submit(p, &token, SECRET_CONTACT, "contact");
    }
    row
}

fn same(address: &str, count: usize) -> Vec<String> {
    vec![address.into(); count]
}

/// `count` different addresses of one /24.
fn each(net: &str, count: u32) -> Vec<String> {
    (0..count).map(|n| format!("{net}.{n}")).collect()
}

fn profile(strict: bool) -> Vec<Value> {
    let (config, base) = config(strict);
    let base = u64::from(base);
    let e = Env::new(&config);
    std::fs::create_dir(e.path("lists")).unwrap();
    for (name, net, size) in LISTS {
        let entries: String = (0..size)
            .map(|n| format!("{net}.0.{}.{}\n", n / 256, n % 256))
            .collect();
        let fetched = service::http::now_ms();
        e.write(
            &format!("lists/{name}.list"),
            &format!("torwache-list 1 {fetched}\n{entries}"),
        );
    }
    let p = Program::start_with(
        &e,
        "127.0.0.1/32",
        &[
            ("TORWACHE_LIST_TOR", NO_SOURCE),
            ("TORWACHE_LIST_DATACENTER", NO_SOURCE),
            ("TORWACHE_LIST_SPAMHAUS_DROP", NO_SOURCE),
        ],
    );
    let quick = |_| MIN_AGE;
    let mut rows = Vec::new();
    let mut add = |name: &str, row: Row, accepted: u32, reason: Option<&str>, bits: [u64; 2]| {
        assert_eq!(row.accepted, accepted, "{name}: {:?}", row.reasons);
        let refused = row.attempts - row.accepted;
        let expected = reason.map(|r| (r.to_string(), refused)).into_iter();
        assert_eq!(row.reasons, expected.collect(), "{name}");
        if !row.bits.is_empty() {
            let seen = [
                *row.bits.iter().min().unwrap(),
                *row.bits.iter().max().unwrap(),
            ];
            assert_eq!(seen, bits, "{name}");
        }
        rows.push(row.json(name));
    };
    let plain = [base, base];

    let mut row = Row::default();
    for _ in 0..20 {
        row.submit(&p, "", SECRET_CONTACT, "contact");
    }
    add("no_script", row, 0, Some("bad_signature"), plain);

    let row = signups(&p, &same("198.18.1.1", 20), quick);
    add("native", row, 20, None, plain);

    // the solution is right but arrives at once
    let mut row = Row::default();
    for ip in same("198.18.1.2", 20) {
        let solved = row.work(&p, &ip).unwrap();
        let reply = solved.send(&p);
        row.attempts += 1;
        assert_ne!(reply.status, 200);
        row.refuse(&reply);
    }
    add("too_fast", row, 0, Some("too_early"), plain);

    let mut row = Row::default();
    let token = row.work(&p, "198.18.1.3").unwrap().token(&p, MIN_AGE);
    // the first, regular use is not an attempt of the bot
    assert_eq!(p.verify(&token).json()["success"], true);
    for _ in 0..20 {
        row.submit(&p, &token, SECRET_CONTACT, "contact");
    }
    add("replay", row, 0, Some("used"), plain);

    for (name, address, secret, action, reason) in [
        (
            "other_form",
            "198.18.1.4",
            SECRET_CONTACT,
            "signup",
            "wrong_action",
        ),
        (
            "other_site",
            "198.18.1.5",
            SECRET_PARTNER,
            "contact",
            "bad_secret",
        ),
    ] {
        let mut row = Row::default();
        let solved: Vec<_> = same(address, 20)
            .iter()
            .map(|ip| row.work(&p, ip).unwrap())
            .collect();
        for s in solved {
            let token = s.token(&p, MIN_AGE);
            row.submit(&p, &token, secret, action);
        }
        add(name, row, 0, Some(reason), plain);
    }

    let slowed = [base, base + 4];
    let row = signups(&p, &same("198.18.1.6", 200), quick);
    // the bulk sender gets everything through, but has to work for it
    let signups_on_one_address = row
        .bits
        .iter()
        .map(|bits| 1u64 << (bits - base))
        .sum::<u64>();
    assert!(
        signups_on_one_address >= 6 * 200,
        "{signups_on_one_address}"
    );
    add("one_address", row, 200, None, slowed);

    let row = signups(&p, &each("198.18.2", 200), quick);
    add("many_addresses", row, 200, None, plain);

    let listed = if strict { [base + 2; 2] } else { plain };
    for (name, net, _) in LISTS {
        let row = signups(&p, &each(&format!("{net}.0.0"), 40), quick);
        add(name, row, 40, None, listed);
        let totals = p.totals("contact");
        assert_eq!(totals[format!("{name}_hit")], 40);
        let slowed = totals[format!("{name}_raised")].as_u64().unwrap_or(0);
        assert_eq!(slowed, if strict { 40 } else { 0 });
    }

    // Many listed addresses, one signup each: every one stays below the rate per address. From
    // the 128th challenge of the list on (40 are counted above) each costs 16 times the work.
    let flood: Vec<_> = (40..240).map(|n| format!("5.0.0.{n}")).collect();
    let row = signups(&p, &flood, quick);
    let units: u64 = row.bits.iter().map(|bits| 1u64 << (bits - base)).sum();
    assert_eq!(units, if strict { 87 * 4 + 113 * 16 } else { 200 });
    add(
        "tor_flood",
        row,
        200,
        None,
        if strict { [base + 2, base + 4] } else { plain },
    );
    let slowed = p.totals("contact")["tor_slowed"].as_u64().unwrap_or(0);
    assert_eq!(slowed, if strict { 113 } else { 0 });

    // uneven pauses of 2 to 7 seconds between opening and submitting
    let paused = |n: u32| Duration::from_millis(u64::from(2000 + n % 12 * 420 + n * 97 % 300));
    let row = signups(&p, &same("198.18.1.7", 12), paused);
    add("human_timing", row, 12, None, plain);

    // simulated visitors while one address sends in bulk: on their own lines and on that one
    let mut bulk = Row::default();
    for ip in same("198.18.1.8", 200) {
        // only the challenge counts for the rate, no need to solve it
        let reply = p.challenge(Some(&ip));
        bulk.attempts += 1;
        bulk.accepted += u32::from(reply.status == 200);
        if reply.status == 200 {
            bulk.bits.push(reply.json()["bits"].as_u64().unwrap());
        }
    }
    assert_eq!(bulk.accepted, 200);
    // from the threshold on every further request of the address costs 16 times the work
    assert!(
        bulk.bits[127..].iter().all(|&bits| bits == base + 4),
        "{:?}",
        bulk.bits
    );
    let row = signups(&p, &each("198.18.3", 30), paused);
    add("visitors_own_line", row, 30, None, plain);
    let row = signups(&p, &same("198.18.1.8", 10), paused);
    add("visitors_shared_line", row, 10, None, [base + 4; 2]);
    rows
}

#[test]
fn every_bot_class_ends_as_documented_in_both_profiles() {
    // each profile has its own process and database; the cost is CPU time per thread
    let strict = std::thread::spawn(|| profile(true));
    let standard = profile(false);
    let strict = strict.join().unwrap();
    if let Some(path) = std::env::var_os("TORWACHE_BOT_REPORT") {
        let data = json!({"standard": standard, "strict": strict});
        std::fs::write(path, serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    }
}
