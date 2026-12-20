//! The whole way with a real used file: challenge, computing, token, redeeming, restart.

use std::path::Path;

use std::sync::Mutex;

use verification::{ChallengeSpec, Reason, SigningKey, UsedList, leading_zero_bits};

const SECRET: &[u8] = b"secret-e2e";
const T: u64 = 1_800_000_000_000;

fn signing_key() -> SigningKey {
    SigningKey::new(&[42; 32]).unwrap()
}

fn challenge(random: u8, now: u64) -> String {
    let spec = ChallengeSpec {
        sitekey: "sk_e2e",
        action: "contact",
        host: "www.example.org",
        bits: 10,
        min_age_ms: 1500,
    };
    signing_key().challenge(&spec, [random; 16], now)
}

/// Computes like the web worker and fetches the token.
fn token(challenge: &str, now: u64) -> String {
    let nonce = (0..)
        .find(|&n| leading_zero_bits(challenge, n) >= 10)
        .unwrap();
    signing_key().solve(challenge, nonce, now).unwrap()
}

fn redeem(used: &Mutex<UsedList>, token: &str, now: u64) -> Result<(), Reason> {
    signing_key()
        .redeem(token, SECRET, "contact", |_| Some(SECRET), used, now)
        .map(|_| ())
}

fn existing_list(path: &Path) {
    std::fs::write(path, "torwache-used 1 0\n").unwrap();
}

#[test]
fn a_token_counts_exactly_once_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("used");
    existing_list(&path);
    let (first, second) = (
        token(&challenge(1, T), T + 2000),
        token(&challenge(2, T), T + 2000),
    );

    let used = Mutex::new(UsedList::open(&path, 10, T + 3000));
    assert_eq!(redeem(&used, &first, T + 3000), Ok(()));
    assert_eq!(redeem(&used, &first, T + 3001), Err(Reason::Used));

    let reopened = Mutex::new(UsedList::open(&path, 10, T + 4000));
    assert_eq!(redeem(&reopened, &first, T + 4000), Err(Reason::Used));
    assert_eq!(redeem(&reopened, &second, T + 4000), Ok(()));
}

#[test]
fn one_computation_yields_at_most_one_acceptance() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("used");
    existing_list(&path);
    let c = challenge(1, T);
    let early = token(&c, T + 2000);
    let late = token(&c, T + 299_000);
    assert_ne!(early, late);

    let used = Mutex::new(UsedList::open(&path, 10, T + 3000));
    assert_eq!(redeem(&used, &early, T + 3000), Ok(()));
    // The early token has expired and the list was tidied: the late one stays used.
    let reopened = Mutex::new(UsedList::open(&path, 10, T + 400_000));
    assert_eq!(redeem(&reopened, &late, T + 400_000), Err(Reason::Used));
}

#[test]
fn without_a_file_nothing_from_before_the_start_is_valid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("used");
    let old = challenge(1, T);
    let old_token = token(&old, T + 2000);

    let used = Mutex::new(UsedList::open(&path, 10, T + 5000));
    assert_eq!(
        redeem(&used, &old_token, T + 5000),
        Err(Reason::BeforeStart)
    );
    // nor a newly fetched token for the old challenge
    assert_eq!(
        redeem(&used, &token(&old, T + 6000), T + 6000),
        Err(Reason::BeforeStart)
    );
    let fresh = token(&challenge(2, T + 6000), T + 8000);
    assert_eq!(redeem(&used, &fresh, T + 8000), Ok(()));

    // the limit survives the next restart
    let reopened = Mutex::new(UsedList::open(&path, 10, T + 9000));
    assert_eq!(
        redeem(&reopened, &old_token, T + 9000),
        Err(Reason::BeforeStart)
    );
}

#[test]
fn an_unreadable_file_counts_like_a_missing_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("used");
    for content in ["nonsense\n", "torwache-used 1 0\nbroken line\n"] {
        std::fs::write(&path, content).unwrap();
        let used = Mutex::new(UsedList::open(&path, 10, T + 5000));
        let old = token(&challenge(1, T), T + 2000);
        assert_eq!(
            redeem(&used, &old, T + 5000),
            Err(Reason::BeforeStart),
            "{content:?}"
        );
    }
}

#[test]
fn half_a_last_line_after_a_crash_does_no_harm() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("used");
    std::fs::write(&path, "torwache-used 1 0\n0102").unwrap();
    let used = Mutex::new(UsedList::open(&path, 10, T + 3000));
    assert_eq!(
        redeem(&used, &token(&challenge(1, T), T + 2000), T + 3000),
        Ok(())
    );
}

#[test]
fn not_writable_means_unavailable_and_nothing_is_consumed() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("volume");
    let path = folder.join("used");
    let used = Mutex::new(UsedList::open(&path, 10, T)); // the folder is missing
    let t = token(&challenge(1, T + 1), T + 2000);
    assert_eq!(redeem(&used, &t, T + 3000), Err(Reason::Unavailable));

    std::fs::create_dir(&folder).unwrap();
    assert_eq!(redeem(&used, &t, T + 4000), Ok(()));
    let reopened = Mutex::new(UsedList::open(&path, 10, T + 5000));
    assert_eq!(redeem(&reopened, &t, T + 5000), Err(Reason::Used));
}

#[test]
fn a_full_list_rejects_instead_of_pushing_out_old_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("used");
    existing_list(&path);
    let used = Mutex::new(UsedList::open(&path, 2, T));
    let tokens: Vec<_> = (1..=3).map(|i| token(&challenge(i, T), T + 2000)).collect();
    assert_eq!(redeem(&used, &tokens[0], T + 3000), Ok(()));
    assert_eq!(redeem(&used, &tokens[1], T + 3000), Ok(()));
    assert_eq!(
        redeem(&used, &tokens[2], T + 3000),
        Err(Reason::Unavailable)
    );
    assert_eq!(redeem(&used, &tokens[0], T + 3000), Err(Reason::Used));

    // once the old entries have expired there is room again
    let later = T + 700_000;
    let new = token(&challenge(4, later), later + 2000);
    assert_eq!(redeem(&used, &new, later + 3000), Ok(()));
}

#[test]
fn the_file_does_not_grow_without_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("used");
    existing_list(&path);
    let used = Mutex::new(UsedList::open(&path, 2, T));
    for i in 0..10u8 {
        let t0 = T + u64::from(i) * 700_000; // everything before has expired each time
        let t = token(&challenge(i, t0), t0 + 2000);
        assert_eq!(redeem(&used, &t, t0 + 3000), Ok(()));
    }
    let lines = std::fs::read_to_string(&path).unwrap().lines().count();
    assert!(lines <= 1 + 2 * 2, "{lines} lines");
}
