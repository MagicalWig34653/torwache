//! Test environment: configuration, secrets and key in an empty folder. Invented values only.

#![allow(dead_code)] // every test file uses only a part

pub mod authenticator;
pub mod dns;
pub mod management;
pub mod program;

use std::net::IpAddr;
use std::path::PathBuf;

use service::manage::StatisticsQuery;
use service::{Issued, Paths, Rejection, Request, Service};
use verification::Resolution;
use verification::leading_zero_bits;
use verification::settings::IpList;

pub const ALL_LISTS: &[IpList] = &[IpList::Tor, IpList::SpamhausDrop, IpList::Datacenter];

/// A list that passes every check: `count` public addresses from 5.0.0.0 upwards plus `extra`.
pub fn list_of(count: u32, extra: &[&str]) -> String {
    let filler =
        (0..count).map(|i| format!("5.{}.{}.{}\n", i / 32_768, (i / 128) % 256, (i % 128) * 2));
    filler
        .chain(extra.iter().map(|e| format!("{e}\n")))
        .collect()
}

pub const T: u64 = 1_800_000_000_000;
pub const SECRET_CONTACT: &str = "secret-contact-0123456789";
pub const SECRET_PARTNER: &str = "secret-partner-0123456789";
pub const ORIGIN_CONTACT: &str = "https://www.example.org";
pub const ORIGIN_PARTNER: &str = "https://partner.example.org";

pub const CONFIG: &str = r#"
[defaults]
pow = { bits = 10 }

[integration.contact]
sitekey = "sk_contact_0001"
secret_file = "{dir}/contact_secret"
hosts = ["www.example.org"]
automation = { mode = "raise" }

[integration.partner]
sitekey = "sk_partner_0002"
secret_file = "{dir}/partner_secret"
hosts = ["partner.example.org"]
rate = { raise_at = 120, slow_at = 400 }
exempt_ips = ["192.0.2.0/24"]
"#;

pub struct Env {
    pub dir: tempfile::TempDir,
}

impl Env {
    pub fn new(config: &str) -> Self {
        let e = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        e.write("contact_secret", &format!("{SECRET_CONTACT}\n"));
        e.write("partner_secret", SECRET_PARTNER);
        e.write("key", &"k".repeat(32));
        e.write("admin_token", &format!("{}\n", program::ADMIN_TOKEN));
        e.write_config(config);
        e
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn write(&self, name: &str, content: &str) {
        std::fs::write(self.path(name), content).unwrap();
    }

    pub fn write_config(&self, config: &str) {
        let dir = self.dir.path().to_str().unwrap();
        self.write("torwache.toml", &config.replace("{dir}", dir));
    }

    pub fn paths(&self) -> Paths {
        Paths {
            config: self.path("torwache.toml"),
            key: self.path("key"),
            db: self.path("torwache.db"),
            lists: self.path("lists"),
        }
    }

    /// A service that has run before: the database is there.
    pub fn service(&self) -> Service {
        self.service_that_loads(&[], T)
    }

    /// A service that loads all three IP lists; none has content until it is updated.
    pub fn service_with_lists(&self, now: u64) -> Service {
        self.service_that_loads(ALL_LISTS, now)
    }

    fn service_that_loads(&self, lists: &[IpList], now: u64) -> Service {
        if !self.path("torwache.db").exists() {
            Service::start(self.paths(), lists, 0).unwrap();
        }
        Service::start(self.paths(), lists, now).unwrap()
    }
}

/// How often something was counted for an integration, as the statistics show it.
pub fn counted(s: &Service, integration: &str, name: &str) -> u64 {
    let query = StatisticsQuery {
        from: Some(0),
        to: Some(u64::MAX / 2),
        resolution: Some(Resolution::Day),
        integration: None,
    };
    let all = s.statistics(&query, T).unwrap();
    all["integrations"][integration]["totals"][name]
        .as_u64()
        .unwrap_or(0)
}

pub fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

pub fn compute(challenge: &str, bits: u8) -> u64 {
    (0..)
        .find(|&n| leading_zero_bits(challenge, n) >= u32::from(bits))
        .unwrap()
}

pub fn contact(s: &Service, from: &str, automation: bool, now: u64) -> Result<Issued, Rejection> {
    let request = Request {
        sitekey: "sk_contact_0001",
        action: "contact",
        automation,
        form: "",
        retry: false,
    };
    s.challenge(&request, Some(ORIGIN_CONTACT), ip(from), now)
}

pub fn partner(s: &Service, from: &str, now: u64) -> Result<Issued, Rejection> {
    let request = Request {
        sitekey: "sk_partner_0002",
        action: "contact",
        automation: false,
        form: "",
        retry: false,
    };
    s.challenge(&request, Some(ORIGIN_PARTNER), ip(from), now)
}

/// Fetch a challenge and solve it 2 s later.
pub fn token(s: &Service, now: u64) -> String {
    let c = contact(s, "198.51.100.1", false, now).unwrap();
    s.solve(
        &c.challenge,
        compute(&c.challenge, c.bits),
        ip("198.51.100.1"),
        now + 2000,
    )
    .unwrap()
}

/// Who changes settings in tests that call the operations directly.
pub fn tester() -> service::db::Author {
    service::db::Author {
        actor: "test".into(),
        via: "api",
    }
}
