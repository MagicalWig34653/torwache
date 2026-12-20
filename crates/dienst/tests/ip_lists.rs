//! IP lists in the service with a set clock: modes per integration, exemptions, age, checks.

mod gemeinsam;

use dienst::Dienst;
use gemeinsam::*;
use pruefung::einstellungen::{self, IpListe};

const HOUR: u64 = 3_600_000;
const TOR_EXIT: &str = "8.8.8.8";

const CONFIG: &str = r#"
[standard]
pow = { bits = 10 }

[einbindung.kontakt]
sitekey = "sk_kontakt_0001"
secret_datei = "{dir}/kontakt_secret"
hosts = ["www.example.org"]
ip_listen = { tor = "erschweren", datacenter = "x" }

[einbindung.partner]
sitekey = "sk_partner_0002"
secret_datei = "{dir}/partner_secret"
hosts = ["partner.example.org"]
ip_listen = { tor = "aus", rechenzentren = "aus" }
"#;

fn config() -> String {
    CONFIG.replace(", datacenter = \"x\"", "")
}

fn load(
    d: &Dienst,
    list: IpListe,
    entries: u32,
    extra: &[&str],
    now: u64,
) -> Result<usize, String> {
    d.update_list(list, &[list_of(entries, extra)], now)
}

fn bits(d: &Dienst, from: &str, now: u64) -> u8 {
    kontakt(d, from, false, now).unwrap().bits
}

fn count(d: &Dienst, integration: &str, what: &str) -> u64 {
    d.zaehler()
        .get(integration)
        .and_then(|c| c.get(what))
        .copied()
        .unwrap_or(0)
}

#[test]
fn hits_count_by_default_and_raise_only_where_set() {
    let u = Umgebung::neu(&config());
    let d = u.service_with_lists(T);
    load(&d, IpListe::Tor, 300, &[TOR_EXIT], T).unwrap();
    load(&d, IpListe::SpamhausDrop, 600, &["9.9.9.9"], T).unwrap();

    assert_eq!(bits(&d, TOR_EXIT, T), 12);
    assert_eq!(partner(&d, TOR_EXIT, T).unwrap().bits, 10);
    assert_eq!(bits(&d, "9.9.9.9", T), 10);
    assert_eq!(bits(&d, "1.1.1.1", T), 10);

    assert_eq!(count(&d, "kontakt", "tor_hit"), 1);
    assert_eq!(count(&d, "kontakt", "tor_raised"), 1);
    assert_eq!(count(&d, "partner", "tor_hit"), 0, "off means not counted");
    assert_eq!(count(&d, "kontakt", "spamhaus_drop_hit"), 1);
    assert_eq!(count(&d, "kontakt", "spamhaus_drop_raised"), 0);
}

#[test]
fn several_hits_do_not_add_up_and_nothing_is_ever_rejected() {
    let u = Umgebung::neu(&config().replace(
        "tor = \"erschweren\"",
        "tor = \"erschweren\", spamhaus_drop = { modus = \"erschweren\", zuschlag_bits = 3 }, \
         rechenzentren = \"erschweren\"",
    ));
    let d = u.service_with_lists(T);
    for (list, entries) in [
        (IpListe::Tor, 300),
        (IpListe::SpamhausDrop, 600),
        (IpListe::Rechenzentren, 5000),
    ] {
        load(&d, list, entries, &[TOR_EXIT], T).unwrap();
    }
    let a = kontakt(&d, TOR_EXIT, false, T).unwrap();
    assert_eq!(a.bits, 13, "the largest surcharge applies, not the sum");
    let nonce = rechne(&a.challenge, a.bits);
    let t = d
        .loese(&a.challenge, nonce, ip(TOR_EXIT), T + 2000)
        .unwrap();
    d.pruefe(SECRET_KONTAKT, &t, "kontakt", T + 3000).unwrap();
    assert_eq!(count(&d, "kontakt", "datacenter_hit"), 1);
    assert_eq!(count(&d, "kontakt", "datacenter_solve_hit"), 1);
}

#[test]
fn own_addresses_are_exempt() {
    let u = Umgebung::neu(&config().replace(
        "hosts = [\"www.example.org\"]",
        "hosts = [\"www.example.org\"]\nausnahme_ips = [\"8.8.8.0/24\"]",
    ));
    let d = u.service_with_lists(T);
    load(&d, IpListe::Tor, 300, &[TOR_EXIT], T).unwrap();
    let a = kontakt(&d, TOR_EXIT, false, T).unwrap();
    assert_eq!(a.bits, 10);
    d.loese(
        &a.challenge,
        rechne(&a.challenge, a.bits),
        ip(TOR_EXIT),
        T + 2000,
    )
    .unwrap();
    assert_eq!(count(&d, "kontakt", "tor_hit"), 0);
    assert_eq!(count(&d, "kontakt", "tor_solve_hit"), 0);
}

#[test]
fn a_list_older_than_seven_days_does_not_count() {
    let u = Umgebung::neu(&config());
    let d = u.service_with_lists(T);
    load(&d, IpListe::Tor, 300, &[TOR_EXIT], T).unwrap();
    let week = 7 * 24 * HOUR;
    assert_eq!(bits(&d, TOR_EXIT, T + week), 12);
    assert_eq!(bits(&d, TOR_EXIT, T + week + 1), 10);
    let status = d.list_status(T + week + HOUR);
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
fn a_bad_update_keeps_the_last_good_list_across_restarts() {
    let u = Umgebung::neu(&config());
    let d = u.service_with_lists(T);
    load(&d, IpListe::Tor, 300, &[TOR_EXIT], T).unwrap();
    let error = load(&d, IpListe::Tor, 300, &["10.0.0.1"], T + HOUR).unwrap_err();
    assert!(error.contains("reserved"), "{error}");
    assert!(
        load(&d, IpListe::Tor, 100, &[], T + HOUR).is_err(),
        "too few"
    );
    assert!(
        load(&d, IpListe::Tor, 700, &[], T + HOUR).is_err(),
        "size jump"
    );
    assert_eq!(bits(&d, TOR_EXIT, T + HOUR), 12);

    let d = u.service_with_lists(T + HOUR);
    assert_eq!(bits(&d, TOR_EXIT, T + HOUR), 12);
    assert_eq!(d.list_status(T + HOUR)[0].age_hours, Some(1));
    let stored = std::fs::read_to_string(u.pfad("lists/tor.list")).unwrap();
    assert!(stored.contains(TOR_EXIT));

    // a stored list that is stale anyway no longer limits the size of the next one
    let later = T + 8 * 24 * HOUR;
    assert_eq!(load(&d, IpListe::Tor, 700, &[], later), Ok(700));
}

#[test]
fn a_damaged_stored_list_is_ignored() {
    let u = Umgebung::neu(&config());
    std::fs::create_dir(u.pfad("lists")).unwrap();
    u.schreibe("lists/tor.list", "torwache-list 1 0\n<html>\n");
    let d = u.service_with_lists(T);
    assert_eq!(d.list_status(T)[0].state, "missing");
    assert_eq!(bits(&d, TOR_EXIT, T), 10);
}

#[test]
fn a_list_that_is_not_loaded_cannot_be_switched_on() {
    let error = einstellungen::lade(&config(), &[]).unwrap_err();
    assert!(error.to_string().contains("ip_listen.tor"), "{error}");
}

#[test]
fn no_integration_may_take_the_name_of_the_health_entry() {
    let toml = config().replace("[einbindung.partner]", "[einbindung.ip_lists]");
    let error = einstellungen::lade(&toml, ALL_LISTS).unwrap_err();
    assert!(error.to_string().contains("ip_lists"), "{error}");
}
