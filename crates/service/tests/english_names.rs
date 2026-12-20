//! The configuration and the commands use English names only.

use std::process::Command;

const CONFIG: &str = r#"
[defaults]
min_age      = { mode = "on", seconds = 1.5 }
pow          = { bits = 16 }
rate         = { mode = "on", window_s = 300, raise_at = 40, reject_at = 128 }
automation   = { mode = "count" }
ip_lists     = { tor = "count", spamhaus_drop = "count", datacenter = "count" }

[integration.contact]
sitekey     = "sk_contact_0001"
secret_file = "{dir}/secret"
hosts       = ["www.example.org"]
exempt_ips  = ["192.0.2.0/24"]
"#;

#[test]
fn check_accepts_english_names_and_rejects_the_old_ones() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("secret"), "0123456789abcdef").unwrap();
    let file = dir.path().join("torwache.toml");
    let check = |config: &str| {
        std::fs::write(&file, config.replace("{dir}", dir.path().to_str().unwrap())).unwrap();
        Command::new(env!("CARGO_BIN_EXE_torwache"))
            .args(["check", file.to_str().unwrap()])
            .output()
            .unwrap()
    };
    let out = check(CONFIG);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for (new, old) in [
        ("[defaults]", "[standard]"),
        ("datacenter =", "rechenzentren ="),
        ("ip_lists ", "ip_listen "),
        ("secret_file", "secret_datei"),
    ] {
        assert!(!check(&CONFIG.replace(new, old)).status.success(), "{old}");
    }
}
