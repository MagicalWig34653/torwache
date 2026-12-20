//! The configuration, the API and the database use English names only.

mod common;

use common::*;
use service::Service;

const CONFIG: &str = r#"
[defaults]
min_age      = { mode = "on", seconds = 1.5 }
pow          = { bits = 16 }
rate         = { mode = "on", window_s = 300, raise_at = 40, reject_at = 128 }
automation   = { mode = "count" }
ip_lists     = { tor = "count", spamhaus_drop = "count", datacenter = "count" }

[integration.contact]
sitekey     = "sk_contact_0001"
secret_file = "{dir}/contact_secret"
hosts       = ["www.example.org"]
exempt_ips  = ["192.0.2.0/24"]
"#;

#[test]
fn the_import_accepts_english_names_and_rejects_the_old_ones() {
    let start = |config: &str| {
        let e = Env::new(config);
        Service::start(e.paths(), ALL_LISTS, T).map(|_| ())
    };
    assert_eq!(start(CONFIG), Ok(()));
    for (new, old) in [
        ("[defaults]", "[standard]"),
        ("datacenter =", "rechenzentren ="),
        ("ip_lists ", "ip_listen "),
        ("secret_file", "secret_datei"),
    ] {
        assert!(start(&CONFIG.replace(new, old)).is_err(), "{old}");
    }
}
