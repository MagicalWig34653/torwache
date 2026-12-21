//! IP lists in the service with a set clock: modes per integration, exemptions, age, checks.

mod common;

use common::*;
use service::Service;
use verification::settings::{self, IpList};

const HOUR: u64 = 3_600_000;
const TOR_EXIT: &str = "8.8.8.8";

const CONFIG_LISTS: &str = r#"
[defaults]
pow = { bits = 10 }

[integration.contact]
sitekey = "sk_contact_0001"
secret_file = "{dir}/contact_secret"
hosts = ["www.example.org"]
ip_lists = { tor = "raise" }

[integration.partner]
sitekey = "sk_partner_0002"
secret_file = "{dir}/partner_secret"
hosts = ["partner.example.org"]
ip_lists = { tor = "off", datacenter = "off" }
"#;

fn load(
    s: &Service,
    list: IpList,
    entries: u32,
    extra: &[&str],
    now: u64,
) -> Result<usize, String> {
    s.update_list(list, &[list_of(entries, extra)], now)
}

fn bits(s: &Service, from: &str, now: u64) -> u8 {
    contact(s, from, false, now).unwrap().bits
}

#[test]
fn hits_count_by_default_and_raise_only_where_set() {
    let e = Env::new(CONFIG_LISTS);
    let s = e.service_with_lists(T);
    load(&s, IpList::Tor, 300, &[TOR_EXIT], T).unwrap();
    load(&s, IpList::SpamhausDrop, 600, &["9.9.9.9"], T).unwrap();

    assert_eq!(bits(&s, TOR_EXIT, T), 12);
    assert_eq!(partner(&s, TOR_EXIT, T).unwrap().bits, 10);
    assert_eq!(bits(&s, "9.9.9.9", T), 10);
    assert_eq!(bits(&s, "1.1.1.1", T), 10);

    assert_eq!(counted(&s, "contact", "tor_hit"), 1);
    assert_eq!(counted(&s, "contact", "tor_raised"), 1);
    assert_eq!(
        counted(&s, "partner", "tor_hit"),
        0,
        "off means not counted"
    );
    assert_eq!(counted(&s, "contact", "spamhaus_drop_hit"), 1);
    assert_eq!(counted(&s, "contact", "spamhaus_drop_raised"), 0);
}

#[test]
fn several_hits_do_not_add_up_and_nothing_is_ever_rejected() {
    let e = Env::new(&CONFIG_LISTS.replace(
        "tor = \"raise\"",
        "tor = \"raise\", spamhaus_drop = { mode = \"raise\", extra_bits = 3 }, \
         datacenter = \"raise\"",
    ));
    let s = e.service_with_lists(T);
    for (list, entries) in [
        (IpList::Tor, 300),
        (IpList::SpamhausDrop, 600),
        (IpList::Datacenter, 5000),
    ] {
        load(&s, list, entries, &[TOR_EXIT], T).unwrap();
    }
    let c = contact(&s, TOR_EXIT, false, T).unwrap();
    assert_eq!(c.bits, 13, "the largest surcharge applies, not the sum");
    let nonce = compute(&c.challenge, c.bits);
    let t = s
        .solve(&c.challenge, nonce, ip(TOR_EXIT), T + 2000)
        .unwrap();
    s.verify(SECRET_CONTACT, &t, "contact", T + 3000).unwrap();
    assert_eq!(counted(&s, "contact", "datacenter_hit"), 1);
    assert_eq!(counted(&s, "contact", "datacenter_solve_hit"), 1);
}

#[test]
fn own_addresses_are_exempt() {
    let e = Env::new(&CONFIG_LISTS.replace(
        "hosts = [\"www.example.org\"]",
        "hosts = [\"www.example.org\"]\nexempt_ips = [\"8.8.8.0/24\"]",
    ));
    let s = e.service_with_lists(T);
    load(&s, IpList::Tor, 300, &[TOR_EXIT], T).unwrap();
    let c = contact(&s, TOR_EXIT, false, T).unwrap();
    assert_eq!(c.bits, 10);
    s.solve(
        &c.challenge,
        compute(&c.challenge, c.bits),
        ip(TOR_EXIT),
        T + 2000,
    )
    .unwrap();
    assert_eq!(counted(&s, "contact", "tor_hit"), 0);
    assert_eq!(counted(&s, "contact", "tor_solve_hit"), 0);
}

#[test]
fn a_list_older_than_seven_days_does_not_count() {
    let e = Env::new(CONFIG_LISTS);
    let s = e.service_with_lists(T);
    load(&s, IpList::Tor, 300, &[TOR_EXIT], T).unwrap();
    let week = 7 * 24 * HOUR;
    assert_eq!(bits(&s, TOR_EXIT, T + week), 12);
    assert_eq!(bits(&s, TOR_EXIT, T + week + 1), 10);
    let status = s.list_status(T + week + HOUR);
    assert_eq!(
        (status[0].name, status[0].state, status[0].age_hours),
        ("tor", "stale", Some(169))
    );
    assert_eq!(
        (status[1].name, status[1].state, status[1].age_hours),
        ("spamhaus_drop", "missing", None)
    );
}

#[test]
fn the_overview_lists_the_status_of_every_list_loaded() {
    let e = Env::new(CONFIG_LISTS);
    let s = e.service_with_lists(T);
    load(&s, IpList::Tor, 300, &[TOR_EXIT], T).unwrap();
    assert_eq!(
        s.overview(T + HOUR).unwrap()["ip_lists"],
        serde_json::json!([
            {"name": "tor", "state": "ok", "age_hours": 1, "entries": 301},
            {"name": "spamhaus_drop", "state": "missing", "age_hours": null, "entries": 0},
            {"name": "datacenter", "state": "missing", "age_hours": null, "entries": 0},
        ])
    );
    // a service that loads no list shows none
    let e = Env::new(CONFIG);
    let s = e.service();
    assert_eq!(s.overview(T).unwrap()["ip_lists"], serde_json::json!([]));
}

#[test]
fn a_bad_update_keeps_the_last_good_list_across_restarts() {
    let e = Env::new(CONFIG_LISTS);
    let s = e.service_with_lists(T);
    load(&s, IpList::Tor, 300, &[TOR_EXIT], T).unwrap();
    let error = load(&s, IpList::Tor, 300, &["10.0.0.1"], T + HOUR).unwrap_err();
    assert!(error.contains("reserved"), "{error}");
    assert!(
        load(&s, IpList::Tor, 100, &[], T + HOUR).is_err(),
        "too few"
    );
    assert!(
        load(&s, IpList::Tor, 700, &[], T + HOUR).is_err(),
        "size jump"
    );
    assert_eq!(bits(&s, TOR_EXIT, T + HOUR), 12);

    let s = e.service_with_lists(T + HOUR);
    assert_eq!(bits(&s, TOR_EXIT, T + HOUR), 12);
    assert_eq!(s.list_status(T + HOUR)[0].age_hours, Some(1));
    let stored = std::fs::read_to_string(e.path("lists/tor.list")).unwrap();
    assert!(stored.contains(TOR_EXIT));

    // a stored list that is stale anyway no longer limits the size of the next one
    let later = T + 8 * 24 * HOUR;
    assert_eq!(load(&s, IpList::Tor, 700, &[], later), Ok(700));
}

#[test]
fn a_damaged_stored_list_is_ignored() {
    let e = Env::new(CONFIG_LISTS);
    std::fs::create_dir(e.path("lists")).unwrap();
    e.write("lists/tor.list", "torwache-list 1 0\n<html>\n");
    let s = e.service_with_lists(T);
    assert_eq!(s.list_status(T)[0].state, "missing");
    assert_eq!(bits(&s, TOR_EXIT, T), 10);
}

#[test]
fn a_list_that_is_not_loaded_cannot_be_switched_on() {
    let error = settings::load(CONFIG_LISTS, &[]).unwrap_err();
    assert!(error.to_string().contains("ip_lists.tor"), "{error}");
}

#[test]
fn no_integration_may_take_the_name_of_the_health_entry() {
    let toml = CONFIG_LISTS.replace("[integration.partner]", "[integration.ip_lists]");
    let error = settings::load(&toml, ALL_LISTS).unwrap_err();
    assert!(error.to_string().contains("ip_lists"), "{error}");
}
