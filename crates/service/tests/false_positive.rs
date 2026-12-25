//! False positive budget (KONZEPT.md section 7): an honest flow, **zero** rejections. Runs with
//! the built-in values and with every example file of the repository. The part in a real browser
//! (Chromium, Firefox, WebKit) comes with the widget (package 4).

mod common;

use std::path::Path;

use common::*;
use service::{Paths, Request, Service};
use verification::settings;

/// The visitor is on every list: a list must never reject.
const VISITOR: &str = "9.9.9.20";

const BUILT_IN: &str = r#"
[integration.contact]
sitekey = "sk_contact_0001"
secret_file = "/run/secrets/contact_secret"
hosts = ["www.example.org"]
"#;

/// The address floods the service with requests of its own: an honest visitor behind it still gets
/// a challenge, solves it and is accepted.
fn visitor_next_to_a_bulk_sender(place: &str, toml: &str) {
    let e = Env::new(&toml.replace("/run/secrets", "{dir}"));
    let integrations = settings::load(toml, ALL_LISTS).unwrap();
    for i in integrations.values() {
        let secret = i.secret_file.as_ref().unwrap().file_name().unwrap();
        e.write(secret.to_str().unwrap(), SECRET_CONTACT);
    }
    let s = e.service_with_lists(T);
    for i in integrations.values() {
        let origin = format!("https://{}", i.hosts.value[0]);
        let request = Request {
            sitekey: &i.sitekey,
            action: "contact",
            automation: false,
            form: "",
            retry: false,
        };
        let challenge = |now| s.challenge(&request, Some(&origin), ip(VISITOR), now);
        for n in 0..2000 {
            challenge(T + n).unwrap_or_else(|e| panic!("{place}: bulk {n} rejected: {e:?}"));
        }
        let c = challenge(T + 3000)
            .unwrap_or_else(|e| panic!("{place}: visitor next to the bulk sender rejected: {e:?}"));
        // hard enough to brake, small enough for a phone within the widget's attempt
        assert!(
            c.bits <= (i.pow_bits.value + 6).min(22),
            "{place}: {} bits",
            c.bits
        );
        let token = s
            .solve(
                &c.challenge,
                compute(&c.challenge, c.bits),
                ip(VISITOR),
                T + 8000,
            )
            .unwrap();
        s.verify(SECRET_CONTACT, &token, "contact", T + 9000)
            .unwrap_or_else(|e| panic!("{place}: visitor's submission rejected: {e:?}"));
    }
}

/// 20 visitors behind one IP, forms open for 15 minutes: renewal after 4 minutes, submission at
/// any time (also shortly before expiry), changes in between. Once without a restart (the rate
/// counts over the whole time), once with restarts between solving and submitting.
fn run(place: &str, toml: &str) {
    visitor_next_to_a_bulk_sender(place, toml);
    visitors_behind_one_ip(place, toml, false);
    visitors_behind_one_ip(place, toml, true);
}

fn visitors_behind_one_ip(place: &str, toml: &str, restarts: bool) {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    let toml = toml.replace("/run/secrets", folder);
    let path = |n: &str| dir.path().join(n);
    std::fs::write(path("torwache.toml"), &toml).unwrap();
    std::fs::write(path("key"), [7u8; 32]).unwrap();
    let integrations = settings::load(&toml, ALL_LISTS).unwrap();
    for i in integrations.values() {
        std::fs::write(i.secret_file.as_ref().unwrap(), SECRET_CONTACT).unwrap();
    }
    let start = |now| {
        let paths = Paths {
            config: path("torwache.toml"),
            key: path("key"),
            db: path("torwache.db"),
            lists: path("lists"),
        };
        Service::start(paths, ALL_LISTS, now).unwrap()
    };

    for i in integrations.values() {
        let host = &i.hosts.value[0];
        let origin = format!("https://{host}");
        // (time, visitor): per visitor challenges at 0, 4, 8, 12 minutes
        let mut plan: Vec<(u64, u64)> = (0..20u64)
            .flat_map(|v| (0..4u64).map(move |n| (T + v * 1000 + n * 240_000, v)))
            .collect();
        plan.sort_unstable();
        let _ = std::fs::remove_file(path("torwache.db"));
        let mut s = start(T);
        for list in ALL_LISTS {
            s.update_list(*list, &[list_of(20_000, &[VISITOR])], T)
                .unwrap();
        }
        for (number, (now, visitor)) in plan.into_iter().enumerate() {
            let request = Request {
                sitekey: &i.sitekey,
                action: "contact",
                automation: false,
                form: "",
                retry: false,
            };
            let c = s
                .challenge(&request, Some(&origin), ip(VISITOR), now)
                .unwrap_or_else(|e| panic!("{place}: challenge {number} rejected: {e:?}"));
            let token = s
                .solve(
                    &c.challenge,
                    compute(&c.challenge, c.bits),
                    ip(VISITOR),
                    now + 5000,
                )
                .unwrap_or_else(|e| panic!("{place}: solution {number} rejected: {e:?}"));
            if restarts && number % 17 == 5 {
                s = start(now + 6000);
            }
            if number % 13 == 3 {
                // a change that changes nothing: settings and secrets are read again
                s.set_defaults(&serde_json::json!({}), false, &tester())
                    .unwrap();
            }
            // up to 299 s after issuing
            let submit = now + 5000 + 1000 + (visitor * 15_700) % 298_001;
            s.verify(SECRET_CONTACT, &token, "contact", submit)
                .unwrap_or_else(|e| panic!("{place}: submission {number} rejected: {e:?}"));
        }
    }
}

#[test]
fn built_in_values_never_reject() {
    run("built-in values", BUILT_IN);
}

#[test]
fn every_example_file_never_rejects() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut checked = 0;
    for folder in ["example", "testvectors"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let file = entry.unwrap().path();
            if file.extension().is_some_and(|e| e == "toml") {
                run(
                    &file.display().to_string(),
                    &std::fs::read_to_string(&file).unwrap(),
                );
                checked += 1;
            }
        }
    }
    assert!(checked >= 2, "example files are missing");
}
