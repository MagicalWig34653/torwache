//! IP lists (KONZEPT.md section 5): accepted only after checks, looked up in memory.

use verification::ip_list::{IpSet, ListError};

/// `count` single public addresses from 5.0.0.0 upwards, spaced so they do not merge.
fn filler(count: u32) -> String {
    (0..count)
        .map(|i| format!("5.{}.{}.{}\n", i / 32_768, (i / 128) % 256, (i % 128) * 2))
        .collect()
}

fn check(extra: &str) -> Result<IpSet, ListError> {
    IpSet::check(&[&format!("{}{extra}\n", filler(10))], 10, None)
}

fn ip(text: &str) -> std::net::IpAddr {
    text.parse().unwrap()
}

#[test]
fn reads_addresses_networks_and_comments_from_several_files() {
    let v4 = "; Example DROP (c) 2026\n1.10.16.0/20 ; SBL1\n# note\n\n9.9.9.9\n";
    let v6 = "2001:678:254::/48 ; SBL2\n";
    let set = IpSet::check(&[v4, v6], 3, None).unwrap();
    assert_eq!(set.len(), 3);
    for inside in [
        "1.10.16.0",
        "1.10.31.255",
        "9.9.9.9",
        "::ffff:9.9.9.9",
        "2001:678:254::1",
    ] {
        assert!(set.contains(ip(inside)), "{inside}");
    }
    for outside in ["1.10.15.255", "1.10.32.0", "9.9.9.8", "2001:678:255::1"] {
        assert!(!set.contains(ip(outside)), "{outside}");
    }
}

#[test]
fn overlapping_networks_are_found() {
    let set = IpSet::check(&["1.0.0.0/8\n1.2.0.0/16\n1.3.3.3\n"], 1, None).unwrap();
    for inside in ["1.1.1.1", "1.2.3.4", "1.200.0.1"] {
        assert!(set.contains(ip(inside)), "{inside}");
    }
}

#[test]
fn rejects_unreadable_content() {
    for junk in ["<html>error</html>", "9.9.9.9/33", "0.0.0.0/0"] {
        assert_eq!(check(junk).unwrap_err(), ListError::Unreadable { line: 11 });
    }
    let empty = IpSet::check(&["1.1.1.1\n", "; only a comment\n"], 1, None);
    assert_eq!(empty.unwrap_err(), ListError::Empty);
}

#[test]
fn rejects_too_few_entries() {
    let err = IpSet::check(&[&filler(9)], 10, None).unwrap_err();
    assert_eq!(err, ListError::TooFew { found: 9, min: 10 });
}

#[test]
fn rejects_private_and_reserved_ranges() {
    for range in [
        "0.1.2.3",
        "10.1.0.0/16",
        "100.64.0.1",
        "127.0.0.1",
        "169.254.1.1",
        "172.20.0.0/16",
        "192.0.2.1",
        "192.168.1.0/24",
        "198.18.0.1",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "255.255.255.255",
        "::1",
        "fe80::1",
        "fd00::/48",
        "ff02::1",
        "2001:db8::/48",
        "2001:2::/48",
        "::ffff:10.0.0.1",
    ] {
        assert_eq!(
            check(range).unwrap_err(),
            ListError::Reserved { line: 11 },
            "{range}"
        );
    }
    // a public network that contains a private one
    assert_eq!(
        check("192.0.0.0/8").unwrap_err(),
        ListError::Reserved { line: 11 }
    );
}

#[test]
fn rejects_networks_that_are_too_wide() {
    for wide in ["8.0.0.0/7", "2a00::/18"] {
        assert_eq!(
            check(wide).unwrap_err(),
            ListError::TooWide { line: 11 },
            "{wide}"
        );
    }
    assert!(check("8.0.0.0/8\n2a00::/19").is_ok());
}

#[test]
fn rejects_a_size_change_of_more_than_half() {
    let with = |count, previous| IpSet::check(&[&filler(count)], 1, Some(previous));
    assert!(with(50, 100).is_ok());
    assert!(with(150, 100).is_ok());
    for count in [49, 151] {
        assert_eq!(
            with(count, 100).unwrap_err(),
            ListError::SizeJump {
                previous: 100,
                found: count as usize
            }
        );
    }
}
