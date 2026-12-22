//! Resolution built in → defaults → integration, per field (KONZEPT.md section 6).

use std::net::IpAddr;

use verification::settings::{Integration, IpList, Level, Mode, Network, Setting, load};

const ALL: &[IpList] = &[IpList::Tor, IpList::SpamhausDrop, IpList::Datacenter];
const EXAMPLE: &str = include_str!("../../../testvectors/settings-example.toml");
const MINIMAL: &str = r#"
[integration.x]
sitekey = "sk_x"
secret_file = "/run/secrets/x"
hosts = ["x.example.org"]
"#;

fn setting<T>(value: T, level: Level) -> Setting<T> {
    Setting { value, level }
}

fn one(toml: &str, name: &str) -> Integration {
    let mut all = load(toml, ALL).unwrap();
    all.remove(name).unwrap()
}

#[test]
fn without_a_setting_the_built_in_values_apply() {
    use Level::BuiltIn as B;
    let x = one(MINIMAL, "x");
    assert_eq!(x.sitekey, "sk_x");
    assert_eq!(x.secret_file.as_deref(), Some("/run/secrets/x".as_ref()));
    assert_eq!(x.min_age_on, setting(true, B));
    assert_eq!(x.min_age_ms, setting(1500, B));
    assert_eq!(x.pow_bits, setting(16, B));
    assert_eq!(x.rate_on, setting(true, B));
    assert_eq!(x.window_s, setting(300, B));
    assert_eq!(x.raise_at, setting(40, B));
    assert_eq!(x.slow_at, setting(128, B));
    for signal in [x.automation, x.tor, x.spamhaus_drop, x.datacenter] {
        assert_eq!(signal.mode, setting(Mode::Count, B));
        assert_eq!(signal.extra_bits, setting(2, B));
    }
    assert_eq!(x.exempt_ips, setting(vec![], B));
    assert_eq!(x.state(false, false), "ok");
}

#[test]
fn the_example_inherits_and_overrides_per_field() {
    use Level::{Defaults, Integration as Own};
    let contact = one(EXAMPLE, "contact");
    assert_eq!(contact.pow_bits, setting(16, Defaults));
    assert_eq!(contact.raise_at, setting(40, Defaults));
    assert_eq!(contact.tor.mode, setting(Mode::Raise, Own));
    assert_eq!(contact.spamhaus_drop.mode, setting(Mode::Count, Defaults));
    assert_eq!(contact.datacenter.mode, setting(Mode::Count, Defaults));

    let partner = one(EXAMPLE, "partner");
    assert_eq!(partner.tor.mode, setting(Mode::Off, Own));
    assert_eq!(partner.raise_at, setting(120, Own));
    assert_eq!(partner.slow_at, setting(400, Own));
    assert_eq!(partner.window_s, setting(300, Defaults));
    assert_eq!(partner.rate_on, setting(true, Defaults));
    let net = Network {
        address: IpAddr::from([192, 0, 2, 0]),
        prefix: 24,
    };
    assert_eq!(partner.exempt_ips, setting(vec![net], Own));
}

#[test]
fn lists_are_replaced_not_merged() {
    let toml = format!(
        "[defaults]\nhosts = [\"a.example.org\"]\nexempt_ips = [\"192.0.2.1\", \"2001:db8::/32\"]\n\
         {MINIMAL}exempt_ips = []\n"
    );
    let x = one(&toml, "x");
    assert_eq!(x.hosts.value, ["x.example.org"]);
    assert_eq!(x.exempt_ips, setting(vec![], Level::Integration));
}

#[test]
fn a_signal_written_as_a_table_inherits_per_field() {
    let toml = format!(
        "[defaults]\nip_lists = {{ tor = \"raise\" }}\n{MINIMAL}\
         ip_lists = {{ tor = {{ extra_bits = 4 }} }}\n\
         automation = {{ mode = \"off\" }}\n\
         min_age = {{ seconds = 2 }}\n"
    );
    let x = one(&toml, "x");
    assert_eq!(x.tor.mode, setting(Mode::Raise, Level::Defaults));
    assert_eq!(x.tor.extra_bits, setting(4, Level::Integration));
    assert_eq!(x.automation.mode.value, Mode::Off);
    assert_eq!(x.min_age_ms, setting(2000, Level::Integration));
}

#[test]
fn a_deviation_downwards_becomes_visible() {
    for addition in ["min_age = { mode = \"off\" }", "rate = { mode = \"off\" }"] {
        assert_eq!(
            one(&format!("{MINIMAL}{addition}"), "x").state(false, false),
            "weakened",
            "{addition}"
        );
    }
}

fn fails(toml: &str, expected: &str) {
    let error = load(toml, ALL).expect_err(toml).to_string();
    assert!(
        error.contains(expected),
        "{toml:?}: {error:?} without {expected:?}"
    );
}

#[test]
fn unknown_keys_fail() {
    fails("[defautls]\n", "defautls");
    for (addition, expected) in [
        ("sitkey = 1", "sitkey"),
        ("pow = { bit = 16 }", "bit"),
        ("rate = { window = 1 }", "window"),
        ("ip_lists = { tro = \"off\" }", "tro"),
        ("ip_lists = { tor = { extra = 1 } }", "extra"),
        ("ip_lists = { tor = \"block\" }", "block"),
    ] {
        fails(&format!("{MINIMAL}{addition}"), expected);
    }
}

#[test]
fn values_outside_the_range_fail() {
    for (addition, expected) in [
        ("min_age = { seconds = 0.4 }", "min_age.seconds"),
        ("min_age = { seconds = 5.1 }", "min_age.seconds"),
        ("min_age = { seconds = nan }", "min_age.seconds"),
        ("pow = { bits = 9 }", "pow.bits"),
        ("pow = { bits = 23 }", "pow.bits"),
        ("rate = { window_s = 3601 }", "rate.window_s"),
        ("rate = { raise_at = 0 }", "rate.raise_at"),
        ("rate = { raise_at = 129 }", "rate.slow_at"),
        ("automation = { extra_bits = 7 }", "automation.extra_bits"),
        (
            "ip_lists = { tor = { extra_bits = 0 } }",
            "ip_lists.tor.extra_bits",
        ),
        ("exempt_ips = [\"192.0.2.0/33\"]", "exempt_ips"),
        ("exempt_ips = [\"0.0.0.0/0\"]", "exempt_ips"),
        ("exempt_ips = [\"office\"]", "exempt_ips"),
    ] {
        fails(&format!("{MINIMAL}{addition}"), expected);
    }
    // also in [defaults], even if every integration overrides it
    fails(
        &format!("[defaults]\npow = {{ bits = 30 }}\n{MINIMAL}pow = {{ bits = 16 }}"),
        "pow.bits",
    );
}

#[test]
fn required_fields_and_duplicate_sitekeys() {
    fails(
        "[integration.x]\nsecret_file = \"/s\"\nhosts = [\"h\"]",
        "sitekey",
    );
    fails(
        "[integration.x]\nsitekey = \"k\"\nsecret_file = \"/s\"",
        "hosts",
    );
    fails("[defaults]\nsitekey = \"k\"", "sitekey");
    fails("[defaults]\nsecret_file = \"/s\"", "secret_file");
    let second = MINIMAL.replace("integration.x", "integration.y");
    fails(&format!("{MINIMAL}{second}"), "sk_x");
}

#[test]
fn a_host_system_keeps_the_secret_itself() {
    let all = load("[integration.x]\nsitekey = \"k\"\nhosts = [\"h\"]", ALL).unwrap();
    assert_eq!(all["x"].secret_file, None);
}

#[test]
fn switching_on_a_list_that_is_not_loaded_is_a_start_error() {
    let without_tor = &[IpList::SpamhausDrop, IpList::Datacenter];
    let error = |toml: &str| load(toml, without_tor).expect_err(toml).to_string();
    for mode in ["count", "raise"] {
        let tor = format!("ip_lists = {{ tor = \"{mode}\" }}");
        // in [defaults] ...
        let e = error(&format!("[defaults]\n{tor}\n{MINIMAL}"));
        assert!(
            e.contains("[defaults]") && e.contains("ip_lists.tor") && e.contains(mode),
            "{e}"
        );
        // ... also without an integration or if every integration switches it off ...
        error(&format!("[defaults]\n{tor}"));
        error(&format!(
            "[defaults]\n{tor}\n{MINIMAL}ip_lists = {{ tor = \"off\" }}"
        ));
        // ... and in the integration
        let e = error(&format!("{MINIMAL}{tor}"));
        assert!(e.contains("[integration.x]"), "{e}");
    }
}

#[test]
fn a_list_not_loaded_without_entry_or_with_off_is_off() {
    let without_tor = &[IpList::SpamhausDrop, IpList::Datacenter];
    for toml in [
        MINIMAL.to_string(),
        format!("[defaults]\nip_lists = {{ tor = \"off\" }}\n{MINIMAL}"),
        format!("{MINIMAL}ip_lists = {{ tor = {{ extra_bits = 4 }} }}"),
    ] {
        let x = load(&toml, without_tor).unwrap().remove("x").unwrap();
        assert_eq!(x.tor.mode.value, Mode::Off, "{toml}");
    }
}

/// The full wording, as the operator sees it when the start or a change is refused.
#[test]
fn error_texts_are_english_and_free_of_rust_notation() {
    let with = |addition: &str| {
        let toml = format!("{MINIMAL}{addition}");
        load(&toml, ALL).expect_err(&toml).to_string()
    };
    // MINIMAL takes lines 1 to 5, the addition is in line 6
    for (addition, expected) in [
        (
            "sitkey = 1",
            "line 6: unknown key \"sitkey\". Allowed: sitekey, secret_file, hosts, \
             min_age, pow, rate, automation, ip_lists, exempt_ips, done_message, active",
        ),
        (
            "ip_lists = { tor = \"block\" }",
            "line 6: unknown value \"block\". Allowed: off, count, raise",
        ),
        (
            "ip_lists = { tor = { extra = 1 } }",
            "line 6: unknown key \"extra\". Allowed: mode, extra_bits",
        ),
        (
            "rate = { mode = \"yes\" }",
            "line 6: unknown value \"yes\". Allowed: on, off",
        ),
        (
            "pow = { bits = \"many\" }",
            "line 6: \"bits\" has a value of the wrong type or size",
        ),
        (
            "pow = { bits = 300 }",
            "line 6: \"bits\" has a value of the wrong type or size",
        ),
        (
            "pow = 16",
            "line 6: \"pow\" has a value of the wrong type or size",
        ),
        ("hosts = [\"h\"]", "line 6: a key appears twice"),
        (
            "pow = {",
            "line 6: not valid TOML (check quotes, brackets and \"=\")",
        ),
        (
            "pow = { bits = 9 }",
            "[integration.x]: pow.bits = 9 is outside the allowed range (10 to 22)",
        ),
        (
            "min_age = { seconds = 0.4 }",
            "[integration.x]: min_age.seconds = 0.4 is outside the allowed range (0.5 to 5)",
        ),
        (
            "exempt_ips = [\"office\"]",
            "[integration.x]: exempt_ips: \"office\" is not a valid address or network \
             (example: 192.0.2.0/24, /0 is not allowed)",
        ),
    ] {
        assert_eq!(with(addition), expected, "{addition}");
    }
    let without_tor = load(&format!("{MINIMAL}ip_lists = {{ tor = \"count\" }}"), &[])
        .unwrap_err()
        .to_string();
    assert_eq!(
        without_tor,
        "[integration.x]: ip_lists.tor = \"count\", but the service does not load this list. \
         Set it to \"off\" or load the list in the service."
    );
}

#[test]
fn an_error_text_repeats_no_secret_entered_by_mistake() {
    for addition in [
        "secret = \"only-invented-123\"",
        "pow = \"only-invented-123\"",
        "x = \"only-invented-123",
    ] {
        let toml = format!("{MINIMAL}{addition}");
        let e = load(&toml, ALL).unwrap_err().to_string();
        assert!(!e.contains("only-invented"), "{e}");
    }
}

#[test]
fn a_wrong_type_without_a_name_in_the_line_names_no_wrong_one() {
    for (toml, expected) in [
        (
            "# a = 1\n[[defaults]]",
            "line 2: value of the wrong type or size",
        ),
        (
            "[defaults]\nhosts = [\n  5,\n]",
            "line 3: value of the wrong type or size",
        ),
        (
            "[defaults]\nip_lists = { tor = 5 }",
            "line 2: \"tor\" has a value of the wrong type or size",
        ),
    ] {
        assert_eq!(load(toml, ALL).unwrap_err().to_string(), expected, "{toml}");
    }
}

#[test]
fn hosts_must_be_plain_host_names() {
    for host in [
        "https://www.example.org",
        "www.example.org:8443",
        "www.example.org/path",
        "*.example.org",
        "WWW.Example.org.",
        "www.example.org ",
        "-bad.example.org",
        "a..example.org",
        "",
    ] {
        let toml = MINIMAL.replace("x.example.org", host);
        let error = load(&toml, ALL).expect_err(host).to_string();
        // names the value and gives an example
        assert!(error.contains("hosts"), "{host:?}: {error}");
        assert!(error.contains(host.trim()), "{host:?}: {error}");
        assert!(error.contains("www.example.org"), "{host:?}: {error}");
    }
    // also in [defaults], even if every integration overrides it
    fails(
        &format!("[defaults]\nhosts = [\"https://a.example.org\"]\n{MINIMAL}"),
        "hosts",
    );
}

#[test]
fn hosts_in_effect_are_lower_case() {
    let toml = MINIMAL.replace("x.example.org", "WWW.Example.org");
    assert_eq!(one(&toml, "x").hosts.value, ["www.example.org"]);
}

#[test]
fn a_sitekey_has_only_letters_digits_underscore_and_hyphen() {
    for sitekey in ["a b\\n", "sk x", "sk/x", "sk.x", "schlüssel"] {
        let toml = MINIMAL.replace("sk_x", sitekey);
        let error = load(&toml, ALL).expect_err(sitekey).to_string();
        assert!(error.contains("sitekey"), "{sitekey:?}: {error}");
        assert!(error.contains("sk_example-1"), "{sitekey:?}: {error}");
    }
    let toml = MINIMAL.replace("sk_x", "Sk_Example-1");
    assert_eq!(one(&toml, "x").sitekey, "Sk_Example-1");
}

#[test]
fn the_done_message_is_on_unless_the_defaults_or_an_integration_switch_it_off() {
    use Level::{BuiltIn, Defaults, Integration as Own};
    assert_eq!(one(MINIMAL, "x").done_message, setting(true, BuiltIn));
    let all_off = format!("[defaults]\ndone_message = \"off\"\n{MINIMAL}");
    assert_eq!(one(&all_off, "x").done_message, setting(false, Defaults));
    let own_on = format!("{all_off}done_message = \"on\"\n");
    assert_eq!(one(&own_on, "x").done_message, setting(true, Own));
}
