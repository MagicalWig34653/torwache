//! Every number the core counts has a fixed code and a German text, so that an operator reads
//! "Zu schnell abgeschickt" and never `too_early`.

use std::collections::BTreeSet;

use verification::{Kind, NAMES, Reason, describe};

#[test]
fn every_reason_has_a_fixed_code_and_a_german_text() {
    for reason in Reason::ALL {
        let name = describe(reason.code())
            .unwrap_or_else(|| panic!("reason {} has no text", reason.code()));
        assert_eq!(name.kind, Kind::Rejected, "{}", name.code);
        assert!(!name.text_de.is_empty());
    }
}

#[test]
fn codes_are_unique_and_stable_in_form() {
    let mut seen = BTreeSet::new();
    for name in NAMES {
        assert!(seen.insert(name.code), "{} twice", name.code);
        assert!(
            name.code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '_'),
            "{} is not snake_case",
            name.code
        );
        assert!(!name.text_de.trim().is_empty(), "{} has no text", name.code);
        assert!(
            !name.text_de.contains('_'),
            "the text of {} shows a code",
            name.code
        );
        assert!(
            name.text_de.chars().next().is_some_and(char::is_uppercase),
            "the text of {} starts small",
            name.code
        );
    }
}

/// Whatever the guard counts is described: the string literals next to `count(` and the
/// counter names per IP list. A new counter without a text fails here.
#[test]
fn everything_the_guard_counts_is_described() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/guard.rs"))
        .expect("guard.rs");
    let mut literals = BTreeSet::new();
    let mut in_list_counters = false;
    for line in source.lines() {
        in_list_counters = match line {
            l if l.starts_with("fn list_counters") => true,
            "}" => false,
            _ => in_list_counters,
        };
        if in_list_counters || line.contains(".count(") || line.contains("self.count(") {
            for (i, part) in line.split('"').enumerate() {
                if i % 2 == 1 {
                    literals.insert(part.to_string());
                }
            }
        }
    }
    assert!(literals.len() > 10, "found only {literals:?}");
    for code in &literals {
        assert!(describe(code).is_some(), "the guard counts {code}");
    }
}

/// The wording of the approved concept (section 5), word for word where it names one.
#[test]
fn the_reasons_read_as_the_concept_names_them() {
    let text = |code: &str| describe(code).unwrap().text_de;
    assert_eq!(text("too_early"), "Zu schnell abgeschickt");
    assert_eq!(
        text("rate_slowed"),
        "Aufgabe stark erschwert wegen sehr vieler Anfragen"
    );
    assert_eq!(text("used"), "Schon benutzt");
    assert_eq!(text("expired"), "Abgelaufen");
    // fakes, a wrong site or action and a wrong solution are all "Ungültig"
    for code in [
        "bad_signature",
        "bad_origin",
        "wrong_action",
        "bad_solution",
    ] {
        assert!(text(code).starts_with("Ungültig"), "{code}: {}", text(code));
    }
}

/// People read these texts, in a screen and in a mail: no word of the trade.
#[test]
fn the_texts_use_no_jargon() {
    const JARGON: &[&str] = &[
        "token",
        "secret",
        "signatur",
        "origin",
        "challenge",
        "nonce",
        "hash",
        "server",
        "rate",
        "api",
        "cookie",
    ];
    for name in NAMES {
        let lower = name.text_de.to_lowercase();
        for word in JARGON {
            assert!(
                !lower.contains(word),
                "the text of {} uses \"{word}\": {}",
                name.code,
                name.text_de
            );
        }
    }
}

#[test]
fn unknown_codes_have_no_text() {
    assert!(describe("nothing_like_it").is_none());
}
