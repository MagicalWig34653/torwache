//! Networks of the exemption list and the configured proxies; sitekey of a challenge.

use verification::settings::Network;
use verification::{ChallengeSpec, SigningKey};

#[test]
fn a_network_contains_only_its_own_addresses() {
    let has = |net: &str, ip: &str| Network::parse(net).unwrap().contains(ip.parse().unwrap());
    assert!(has("192.0.2.0/24", "192.0.2.255"));
    assert!(!has("192.0.2.0/24", "192.0.3.0"));
    assert!(has("192.0.2.7", "192.0.2.7"));
    assert!(!has("192.0.2.7", "192.0.2.8"));
    assert!(has("2001:db8::/32", "2001:db8:ffff::1"));
    assert!(!has("2001:db8::/32", "2001:db9::1"));
    assert!(has("10.0.0.0/8", "::ffff:10.1.2.3"));
    assert!(!has("10.0.0.0/8", "2001:db8::1"));
    for nonsense in ["", "example.org", "192.0.2.0/33", "192.0.2.0/0", "::/0"] {
        assert_eq!(Network::parse(nonsense), None, "{nonsense}");
    }
}

#[test]
fn a_sitekey_comes_only_from_a_genuine_challenge() {
    let key = SigningKey::new(&[1; 32]).unwrap();
    let spec = ChallengeSpec {
        sitekey: "sk_net",
        action: "a",
        host: "example.org",
        form: "",
        bits: 10,
        min_age_ms: 0,
    };
    let challenge = key.challenge(&spec, [1; 16], 0);
    assert_eq!(key.sitekey_of(&challenge).as_deref(), Some("sk_net"));
    let foreign = SigningKey::new(&[2; 32]).unwrap();
    assert_eq!(foreign.sitekey_of(&challenge), None);
}
