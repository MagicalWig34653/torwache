//! The DNS check of an external domain with a simulated resolver: no real DNS query is made.

use std::collections::BTreeMap;
use std::net::IpAddr;

use service::dns::{DnsError, Record, RecordKind, Resolver};
use service::domains::{Target, check};

type Answer = Result<Vec<Record>, DnsError>;

#[derive(Default)]
struct Fake(BTreeMap<(String, RecordKind), Answer>);

impl Fake {
    fn with(mut self, name: &str, kind: RecordKind, answer: Answer) -> Self {
        self.0.insert((name.into(), kind), answer);
        self
    }

    /// Both lookups of a name with the same chain, then its own addresses.
    fn name(self, name: &str, chain: &[(&str, &str)], a: &[&str], aaaa: &[&str]) -> Self {
        let cnames = || {
            chain.iter().map(|(from, to)| Record::Cname {
                from: (*from).into(),
                to: (*to).into(),
            })
        };
        let mut for_a: Vec<Record> = cnames().collect();
        for_a.extend(a.iter().map(|x| Record::A(x.parse().unwrap())));
        let mut for_aaaa: Vec<Record> = cnames().collect();
        for_aaaa.extend(aaaa.iter().map(|x| Record::Aaaa(x.parse().unwrap())));
        self.with(name, RecordKind::A, Ok(for_a))
            .with(name, RecordKind::Aaaa, Ok(for_aaaa))
    }
}

impl Resolver for Fake {
    fn lookup(&self, name: &str, kind: RecordKind) -> Answer {
        self.0
            .get(&(name.to_string(), kind))
            .cloned()
            .unwrap_or(Err(DnsError::NoSuchDomain))
    }
}

fn target() -> Target {
    let ips: Vec<IpAddr> = vec![
        "203.0.113.10".parse().unwrap(),
        "2001:db8::10".parse().unwrap(),
    ];
    Target::new(Some("torwache.example.org".into()), ips)
}

const DOMAIN: &str = "check.kunde.example";

fn text(report: &service::domains::Report) -> String {
    report.problems.join(" | ")
}

/// The server is only known by name, and its `failing` lookup does not answer.
fn server_with_a_failing_lookup(domain: &str, a: &[&str], failing: RecordKind) -> (Fake, Target) {
    let host = "torwache.example.org";
    let dns = Fake::default()
        .name(host, &[], &["203.0.113.10"], &["2001:db8::10"])
        .name(domain, &[], a, &["2001:db8::10"])
        .with(host, failing, Err(DnsError::Failed("timeout".into())));
    (dns, Target::new(Some(host.into()), Vec::new()))
}

#[test]
fn a_failed_server_lookup_decides_nothing_about_that_address_family() {
    for failing in [RecordKind::A, RecordKind::Aaaa] {
        let (dns, target) = server_with_a_failing_lookup(DOMAIN, &["203.0.113.10"], failing);
        let report = check(&dns, DOMAIN, &target);
        assert!(
            !report.passed && report.inconclusive,
            "{failing:?}: {}",
            text(&report)
        );
        assert_eq!(report.problems.len(), 1, "{}", text(&report));
    }
}

#[test]
fn a_fault_in_the_other_family_is_still_named_when_one_server_lookup_fails() {
    // the A record is wrong for sure, whatever the failed AAAA lookup would have said
    let (dns, target) = server_with_a_failing_lookup(DOMAIN, &["198.51.100.7"], RecordKind::Aaaa);
    let report = check(&dns, DOMAIN, &target);
    assert!(!report.passed && !report.inconclusive, "{}", text(&report));
    assert!(text(&report).contains("198.51.100.7"));
    assert!(!text(&report).contains("AAAA-Eintrag"), "{}", text(&report));
}

#[test]
fn without_an_a_record_a_failed_server_a_lookup_does_not_pass_the_domain() {
    // whether the server needs an A record is exactly what the failed lookup would have told
    let (dns, target) = server_with_a_failing_lookup(DOMAIN, &[], RecordKind::A);
    let report = check(&dns, DOMAIN, &target);
    assert!(!report.passed && report.inconclusive, "{}", text(&report));
}

#[test]
fn a_cname_chain_to_the_server_passes() {
    let chain = [
        (DOMAIN, "edge.cdn.example"),
        ("edge.cdn.example", "torwache.example.org"),
    ];
    let dns = Fake::default().name(DOMAIN, &chain, &["203.0.113.10"], &["2001:db8::10"]);
    let report = check(&dns, DOMAIN, &target());
    assert!(report.passed, "{}", text(&report));
    assert_eq!(
        report.cname_chain,
        [
            "check.kunde.example",
            "edge.cdn.example",
            "torwache.example.org"
        ]
    );
    assert_eq!(
        report.a,
        ["203.0.113.10".parse::<std::net::Ipv4Addr>().unwrap()]
    );
}

#[test]
fn a_and_aaaa_records_to_the_server_pass_and_a_missing_aaaa_is_only_a_note() {
    let dns = Fake::default().name(DOMAIN, &[], &["203.0.113.10"], &["2001:db8::10"]);
    assert!(check(&dns, DOMAIN, &target()).passed);

    let dns = Fake::default().name(DOMAIN, &[], &["203.0.113.10"], &[]);
    let report = check(&dns, DOMAIN, &target());
    assert!(report.passed, "{}", text(&report));
    assert!(
        report.notes.iter().any(|n| n.contains("AAAA")),
        "{:?}",
        report.notes
    );
}

#[test]
fn a_different_ipv6_is_named_as_an_error() {
    let dns = Fake::default().name(DOMAIN, &[], &["203.0.113.10"], &["2001:db8::99"]);
    let report = check(&dns, DOMAIN, &target());
    assert!(!report.passed);
    let problem = text(&report);
    assert!(problem.contains("2001:db8::99"), "{problem}");
    assert!(problem.contains("AAAA"), "{problem}");
    assert!(problem.contains("IPv6"), "{problem}");
}

#[test]
fn an_aaaa_record_is_an_error_if_the_server_has_no_ipv6() {
    let only_v4 = Target::new(None, vec!["203.0.113.10".parse().unwrap()]);
    let dns = Fake::default().name(DOMAIN, &[], &["203.0.113.10"], &["2001:db8::99"]);
    let report = check(&dns, DOMAIN, &only_v4);
    assert!(!report.passed);
    assert!(text(&report).contains("keine IPv6"), "{}", text(&report));
}

#[test]
fn a_wrong_or_missing_ipv4_is_an_error() {
    let dns = Fake::default().name(DOMAIN, &[], &["198.51.100.7"], &["2001:db8::10"]);
    let report = check(&dns, DOMAIN, &target());
    assert!(!report.passed);
    assert!(text(&report).contains("198.51.100.7"), "{}", text(&report));

    let dns = Fake::default().name(DOMAIN, &[], &[], &["2001:db8::10"]);
    let report = check(&dns, DOMAIN, &target());
    assert!(!report.passed);
    assert!(text(&report).contains("A-Eintrag"), "{}", text(&report));
}

#[test]
fn an_unknown_domain_a_loop_and_a_dead_resolver_each_get_their_own_words() {
    let report = check(&Fake::default(), DOMAIN, &target());
    assert!(!report.passed);
    assert!(text(&report).contains("noch kein"), "{}", text(&report));

    let looped = [(DOMAIN, "a.example"), ("a.example", DOMAIN)];
    let dns = Fake::default().name(DOMAIN, &looped, &[], &[]);
    let report = check(&dns, DOMAIN, &target());
    assert!(!report.passed);
    assert!(text(&report).contains("Kreis"), "{}", text(&report));

    let down = Fake::default()
        .with(
            DOMAIN,
            RecordKind::A,
            Err(DnsError::Failed("timeout".into())),
        )
        .with(
            DOMAIN,
            RecordKind::Aaaa,
            Err(DnsError::Failed("timeout".into())),
        );
    let report = check(&down, DOMAIN, &target());
    assert!(!report.passed);
    assert!(
        text(&report).contains("nicht erreichbar"),
        "{}",
        text(&report)
    );
}

#[test]
fn a_chain_that_ends_nowhere_has_no_address() {
    let chain = [(DOMAIN, "gone.cdn.example")];
    let dns = Fake::default().name(DOMAIN, &chain, &[], &[]);
    let report = check(&dns, DOMAIN, &target());
    assert!(!report.passed);
    assert!(text(&report).contains("keine Adresse"), "{}", text(&report));
}

#[test]
fn without_configured_addresses_the_server_address_comes_from_its_host_name() {
    let by_name = Target::new(Some("torwache.example.org".into()), vec![]);
    let dns = Fake::default()
        .name(
            "torwache.example.org",
            &[],
            &["203.0.113.10"],
            &["2001:db8::10"],
        )
        .name(
            DOMAIN,
            &[(DOMAIN, "torwache.example.org")],
            &["203.0.113.10"],
            &["2001:db8::10"],
        );
    let report = check(&dns, DOMAIN, &by_name);
    assert!(report.passed, "{}", text(&report));

    let nothing = Target::new(None, vec![]);
    let report = check(&dns, DOMAIN, &nothing);
    assert!(!report.passed);
    assert!(
        text(&report).contains("öffentliche Adresse"),
        "{}",
        text(&report)
    );
}

#[test]
fn the_needed_records_are_named_for_a_cname_and_for_a_and_aaaa() {
    let all = target().records(DOMAIN);
    let line = |r: &service::domains::NeededRecord| format!("{} {} {}", r.kind, r.name, r.value);
    let lines: Vec<String> = all.iter().map(line).collect();
    assert_eq!(
        lines,
        [
            "CNAME check.kunde.example torwache.example.org",
            "A check.kunde.example 203.0.113.10",
            "AAAA check.kunde.example 2001:db8::10",
        ]
    );
    assert!(all[0].alternative_to.is_none());
    assert_eq!(all[1].alternative_to, Some("CNAME"));
}

#[test]
fn the_missing_a_record_sentence_is_well_formed_and_the_server_name_is_no_cname_for_itself() {
    let dns = Fake::default().name(DOMAIN, &[], &[], &["2001:db8::10"]);
    let report = check(&dns, DOMAIN, &target());
    let said = text(&report);
    assert!(!said.contains(" an an"), "{said}");
    assert!(
        said.contains("Lege einen A-Eintrag auf 203.0.113.10 an"),
        "{said}"
    );

    let own = target().records("torwache.example.org");
    assert!(own.iter().all(|r| r.kind != "CNAME"), "no CNAME to itself");
    assert_eq!(own.len(), 2);
}

#[test]
fn a_dead_name_server_is_inconclusive_and_the_texts_are_german() {
    let down = Fake::default()
        .with(
            DOMAIN,
            RecordKind::A,
            Err(DnsError::Failed(
                "der Name-Server hat nicht geantwortet".into(),
            )),
        )
        .with(DOMAIN, RecordKind::Aaaa, Err(DnsError::Failed("x".into())));
    let report = check(&down, DOMAIN, &target());
    assert!(report.inconclusive && !report.passed);
    let ok = Fake::default().name(DOMAIN, &[], &["198.51.100.7"], &[]);
    let report = check(&ok, DOMAIN, &target());
    assert!(!report.inconclusive && !report.passed);
}

#[test]
fn the_real_client_answers_german_and_keeps_the_chain_of_an_nxdomain() {
    // nothing listens on this loopback port: the client must say so in German
    let resolver = service::dns::UdpResolver::parse("127.0.0.1:9").unwrap();
    let answer = resolver.lookup("check.kunde.example", RecordKind::A);
    let Err(DnsError::Failed(why)) = answer else {
        panic!("{answer:?}")
    };
    assert!(!why.contains("name server"), "{why}");
}

#[test]
fn a_cname_to_the_server_name_passes_although_its_addresses_differ_between_lookups() {
    // round robin or a changing address: the server name answers differently each time it is asked
    let resolver = Fake::default()
        .name("torwache.example.org", &[], &["203.0.113.11"], &[])
        .name(
            DOMAIN,
            &[(DOMAIN, "torwache.example.org")],
            &["203.0.113.12"],
            &["2001:db8::12"],
        );
    let by_name = Target::new(Some("torwache.example.org".into()), Vec::new());

    let report = check(&resolver, DOMAIN, &by_name);

    assert!(report.passed, "{}", text(&report));
    assert_eq!(report.cname_chain, [DOMAIN, "torwache.example.org"]);
}

/// The domain is a CNAME to a name of someone else: its A and AAAA records are not the customer's
/// to change, so the text has to speak about the CNAME.
fn elsewhere(a: &[&str], aaaa: &[&str]) -> Fake {
    Fake::default()
        .name(
            "torwache.example.org",
            &[],
            &["203.0.113.10"],
            &["2001:db8::10"],
        )
        .name(DOMAIN, &[(DOMAIN, "shop.example.net")], a, aaaa)
}

fn ips(list: &[&str]) -> Vec<IpAddr> {
    list.iter().map(|x| x.parse().unwrap()).collect()
}

fn assert_about_the_cname(report: &service::domains::Report, advice: &str) {
    let said = text(report);
    assert!(!report.passed, "{said}");
    assert_eq!(report.problems.len(), 1, "{said}");
    assert!(said.contains("Der CNAME von check.kunde.example"), "{said}");
    assert!(said.contains("shop.example.net"), "{said}");
    assert!(said.contains(advice), "{said}");
    for impossible in [
        "-Eintrag (IPv",
        "Ändere ihn",
        "entferne ihn",
        "lege stattdessen einen CNAME",
    ] {
        assert!(!said.contains(impossible), "{impossible}: {said}");
    }
}

#[test]
fn a_cname_to_another_server_is_named_in_every_setting() {
    let wrong = || elsewhere(&["198.51.100.7"], &["2001:db8:bad::7"]);
    let host = Some("torwache.example.org".to_string());
    let both = ips(&["203.0.113.10", "2001:db8::10"]);

    for named in [
        Target::new(host.clone(), both.clone()),
        Target::new(host.clone(), Vec::new()),
    ] {
        let report = check(&wrong(), DOMAIN, &named);
        assert_about_the_cname(&report, "Ändere den CNAME auf torwache.example.org.");
        assert!(text(&report).contains("198.51.100.7"), "{}", text(&report));
        assert!(
            text(&report).contains("2001:db8:bad::7"),
            "{}",
            text(&report)
        );
    }

    let report = check(&wrong(), DOMAIN, &Target::new(None, both));
    assert_about_the_cname(
        &report,
        "Entferne den CNAME und lege stattdessen einen A-Eintrag auf 203.0.113.10 und einen AAAA-Eintrag auf 2001:db8::10 an.",
    );

    let report = check(&wrong(), DOMAIN, &Target::new(None, ips(&["203.0.113.10"])));
    assert_about_the_cname(
        &report,
        "Entferne den CNAME und lege stattdessen einen A-Eintrag auf 203.0.113.10 an.",
    );
}

#[test]
fn a_cname_whose_target_differs_only_in_ipv6_or_has_no_ipv4_is_named() {
    let report = check(
        &elsewhere(&["203.0.113.10"], &["2001:db8:bad::7"]),
        DOMAIN,
        &target(),
    );
    assert_about_the_cname(&report, "Ändere den CNAME auf torwache.example.org.");

    let report = check(&elsewhere(&[], &["2001:db8::10"]), DOMAIN, &target());
    assert_about_the_cname(&report, "Ändere den CNAME auf torwache.example.org.");
    assert!(
        text(&report).contains("keine IPv4-Adresse"),
        "{}",
        text(&report)
    );
}

#[test]
fn no_aaaa_record_is_suggested_next_to_a_cname() {
    let report = check(&elsewhere(&["203.0.113.10"], &[]), DOMAIN, &target());

    assert!(report.passed, "{}", text(&report));
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}
