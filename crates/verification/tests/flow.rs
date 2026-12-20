//! Challenge, solution, token against the fixed vectors in `testvectors/protocol.json`.

use serde_json::Value;
use std::sync::Mutex;

use verification::{ChallengeSpec, Reason, SigningKey, UsedList, leading_zero_bits};

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../../testvectors/protocol.json")).unwrap()
}

fn text<'a>(v: &'a Value, field: &str) -> &'a str {
    v[field].as_str().unwrap()
}

fn number(v: &Value, field: &str) -> u64 {
    v[field].as_u64().unwrap()
}

fn signing_key(v: &Value) -> SigningKey {
    SigningKey::new(text(v, "key").as_bytes()).unwrap()
}

#[test]
fn challenge_matches_the_vector() {
    let v = vectors();
    let s = &v["spec"];
    let spec = ChallengeSpec {
        sitekey: text(s, "sitekey"),
        action: text(s, "action"),
        host: text(s, "host"),
        bits: number(s, "bits") as u8,
        min_age_ms: number(s, "min_age_ms"),
    };
    let random = std::array::from_fn(|i| i as u8);
    let challenge = signing_key(&v).challenge(&spec, random, number(&v, "issued_ms"));
    assert_eq!(challenge, text(&v, "challenge"));
}

#[test]
fn zero_bits_as_in_the_vector() {
    let v = vectors();
    assert_eq!(
        u64::from(leading_zero_bits(
            text(&v, "challenge"),
            number(&v, "nonce")
        )),
        number(&v, "nonce_zero_bits")
    );
}

#[test]
fn solving_follows_the_vectors() {
    let v = vectors();
    let k = signing_key(&v);
    for case in v["solve"].as_array().unwrap() {
        let result = k.solve(
            text(case, "challenge"),
            number(case, "nonce"),
            number(case, "now_ms"),
        );
        let name = text(case, "name");
        match case["reason"].as_str() {
            None => assert!(result.is_ok(), "{name}: {result:?}"),
            Some(r) => assert_eq!(result.map_err(Reason::code), Err(r), "{name}"),
        }
    }
    let token = k.solve(
        text(&v, "challenge"),
        number(&v, "nonce"),
        number(&v, "solved_ms"),
    );
    assert_eq!(token.unwrap(), text(&v, "token"));
}

#[test]
fn redeeming_follows_the_vectors() {
    let v = vectors();
    let k = signing_key(&v);
    for case in v["redeem"].as_array().unwrap() {
        let name = text(case, "name");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("used");
        // an existing, empty list: otherwise "before_start" would apply
        std::fs::write(&path, "torwache-used 1 0\n").unwrap();
        let used = Mutex::new(UsedList::open(&path, 10, number(case, "now_ms")));
        let result = k.redeem(
            text(case, "token"),
            text(case, "secret").as_bytes(),
            text(case, "action"),
            |sitekey| (sitekey == "sk_test_0001").then_some(b"secret-contact".as_slice()),
            &used,
            number(case, "now_ms"),
        );
        match case["reason"].as_str() {
            None => {
                let c = result.expect(name);
                assert_eq!(c.hostname, "www.example.org");
                assert_eq!(c.action, "contact");
                assert_eq!(c.issued_ms, number(&v, "solved_ms"));
            }
            Some(r) => assert_eq!(result.err().map(Reason::code), Some(r), "{name}"),
        }
    }
}

#[test]
fn a_short_signing_key_is_rejected() {
    assert!(SigningKey::new(&[7; 31]).is_none());
    assert!(SigningKey::new(&[7; 32]).is_some());
}
