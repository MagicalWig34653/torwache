//! The database: a token counts once, also across restarts, and numbers expire.

mod common;

use common::program::Program;
use common::*;
use service::db::Db;
use verification::{Count, Reason, Resolution, Store};

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;

fn open(e: &Env, max_used: usize, now: u64) -> Db {
    Db::open(&e.path("torwache.db"), max_used, now, || Ok(Vec::new())).unwrap()
}

fn take(db: &Db, id: &str, challenge: u64, now: u64) -> Result<(), Reason> {
    db.consume(id, challenge, challenge + 600_000, now)
}

#[test]
fn a_token_counts_exactly_once_also_after_a_restart() {
    let e = Env::new(CONFIG);
    let db = open(&e, 10, T);
    assert_eq!(take(&db, "a", T + 1, T + 3000), Ok(()));
    assert_eq!(take(&db, "a", T + 1, T + 3001), Err(Reason::Used));
    drop(db);
    let db = open(&e, 10, T + 4000);
    assert_eq!(take(&db, "a", T + 1, T + 4000), Err(Reason::Used));
    assert_eq!(take(&db, "b", T + 1, T + 4000), Ok(()));
}

#[test]
fn a_new_database_knows_nothing_from_before() {
    let e = Env::new(CONFIG);
    let db = open(&e, 10, T);
    assert_eq!(take(&db, "a", T - 1, T + 1), Err(Reason::BeforeStart));
    drop(db);
    // the limit stays where the database began
    let db = open(&e, 10, T + 9000);
    assert_eq!(take(&db, "a", T - 1, T + 9000), Err(Reason::BeforeStart));
    assert_eq!(take(&db, "b", T + 1, T + 9000), Ok(()));
}

#[test]
fn a_full_list_rejects_instead_of_pushing_out_old_entries() {
    let e = Env::new(CONFIG);
    let db = open(&e, 2, T);
    assert_eq!(take(&db, "a", T, T + 1), Ok(()));
    assert_eq!(take(&db, "b", T, T + 1), Ok(()));
    assert_eq!(take(&db, "c", T, T + 1), Err(Reason::Unavailable));
    assert_eq!(take(&db, "a", T, T + 1), Err(Reason::Used));
    // once the old entries have expired there is room again
    let later = T + 700_000;
    assert_eq!(take(&db, "c", later, later), Ok(()));
}

#[test]
fn not_writable_means_unavailable_and_nothing_is_consumed() {
    let e = Env::new(CONFIG);
    let db = open(&e, 10, T);
    let other = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    assert_eq!(take(&db, "a", T + 1, T + 1), Err(Reason::Unavailable));
    other.execute_batch("ROLLBACK").unwrap();
    assert_eq!(take(&db, "a", T + 1, T + 1), Ok(()));
}

#[test]
fn a_damaged_database_stops_the_start() {
    let e = Env::new(CONFIG);
    e.write("torwache.db", "this is not a database, but someone's notes");
    let error = Db::open(&e.path("torwache.db"), 10, T, || Ok(Vec::new()))
        .err()
        .unwrap();
    assert!(error.contains("torwache.db"), "{error}");
}

#[test]
fn numbers_add_up_per_slot_and_can_be_forgotten() {
    let e = Env::new(CONFIG);
    let db = open(&e, 10, T);
    let day = T - T % DAY;
    let count = |resolution, time_ms, count| Count {
        integration: "contact".into(),
        name: "ok".into(),
        resolution,
        time_ms,
        count,
    };
    db.add(&[
        count(Resolution::Hour, day, 2),
        count(Resolution::Day, day, 2),
    ])
    .unwrap();
    db.add(&[
        count(Resolution::Hour, day, 1),
        count(Resolution::Hour, day + HOUR, 4),
        count(Resolution::Day, day, 5),
    ])
    .unwrap();

    let sums = |resolution| {
        let mut rows: Vec<_> = db
            .counts(resolution, 0, u64::MAX / 2)
            .unwrap()
            .iter()
            .map(|n| (n.time_ms, n.count))
            .collect();
        rows.sort_unstable();
        rows
    };
    assert_eq!(sums(Resolution::Hour), [(day, 3), (day + HOUR, 4)]);
    assert_eq!(sums(Resolution::Day), [(day, 7)]);
    assert_eq!(
        db.counts(Resolution::Hour, day + HOUR, day + 2 * HOUR)
            .unwrap()
            .len(),
        1
    );

    db.forget_counts(Resolution::Hour, day + HOUR).unwrap();
    assert_eq!(sums(Resolution::Hour), [(day + HOUR, 4)]);
    assert_eq!(sums(Resolution::Day), [(day, 7)]);
}

#[test]
fn the_database_is_readable_only_by_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let e = Env::new(CONFIG);
    // open, so that the WAL files exist
    let db = open(&e, 10, T);
    assert_eq!(take(&db, "a", T + 1, T + 3000), Ok(()));
    for name in ["torwache.db", "torwache.db-wal"] {
        let mode = std::fs::metadata(e.path(name))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{name}: {mode:o}");
    }
}

/// v0.3.0 saved any host and sitekey. Such a row must not stop the update.
#[test]
fn a_wrong_host_or_sitekey_stored_earlier_only_warns_at_the_start() {
    let e = Env::new(CONFIG);
    let row = |sitekey: &str, host: &str, secret: &str| serde_json::json!({"sitekey": sitekey, "hosts": [host], "secret_file": e.path(secret)});
    let stored = vec![
        (
            String::new(),
            serde_json::json!({"hosts": ["*.example.org", "example.org:80"]}),
        ),
        (
            "contact".into(),
            row("a b", "https://www.example.org", "contact_secret"),
        ),
        (
            "partner".into(),
            row("sk_partner_0002", "partner.example.org", "partner_secret"),
        ),
    ];
    drop(Db::open(&e.path("torwache.db"), 10, T, || Ok(stored)).unwrap());

    let p = Program::start(&e, "");
    for (place, value) in [
        ("defaults:", "\"*.example.org\""),
        ("integration \"contact\":", "\"https://www.example.org\""),
        ("integration \"contact\":", "sitekey \"a b\""),
    ] {
        let found = p
            .seen
            .iter()
            .any(|l| l.starts_with("warning: ") && l.contains(place) && l.contains(value));
        assert!(found, "{place} {value}: {:?}", p.seen);
    }
    // every place is named the way the API names it, also with several wrong values in one place
    let toml = |text: &str| text.contains("[integration.") || text.contains("[defaults]");
    assert!(!p.seen.iter().any(|l| toml(l)), "{:?}", p.seen);
    assert_eq!(p.ask("sk_partner_0002", ORIGIN_PARTNER, &[]).status, 200);

    // the other integration can be changed, the wrong one only into a valid form
    let partner = "/admin/v1/integrations/partner";
    let contact = "/admin/v1/integrations/contact";
    let off = serde_json::json!({"active": "off"});
    let a = p.admin("PATCH", partner, off.clone());
    assert_eq!(a.status, 200, "{}", a.text);
    let a = p.admin("PATCH", contact, off);
    assert_eq!(a.status, 400, "{}", a.text);
    assert!(a.text.contains("sitekey") && !toml(&a.text), "{}", a.text);
    let a = p.admin(
        "PATCH",
        "/admin/v1/defaults",
        serde_json::json!({"pow": {"bits": 12}}),
    );
    assert_eq!(a.status, 400, "{}", a.text);
    assert!(
        a.text.contains("example.org:80") && !toml(&a.text),
        "{}",
        a.text
    );
    let fixed = serde_json::json!({"hosts": ["www.example.org"], "sitekey": "sk_contact_0001"});
    let a = p.admin("PATCH", contact, fixed);
    assert_eq!(a.status, 200, "{}", a.text);
    assert_eq!(p.ask("sk_contact_0001", ORIGIN_CONTACT, &[]).status, 200);
}

#[test]
fn a_database_of_the_first_layout_gets_a_history_and_keeps_everything() {
    let e = Env::new(CONFIG);
    let path = e.path("torwache.db");
    {
        let old = rusqlite::Connection::open(&path).unwrap();
        old.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value INTEGER NOT NULL);
             CREATE TABLE used (id TEXT PRIMARY KEY, until_ms INTEGER NOT NULL) WITHOUT ROWID;
             CREATE TABLE sections (name TEXT PRIMARY KEY, body TEXT NOT NULL);
             CREATE TABLE numbers (
                 resolution TEXT NOT NULL, time_ms INTEGER NOT NULL, integration TEXT NOT NULL,
                 name TEXT NOT NULL, count INTEGER NOT NULL,
                 PRIMARY KEY (resolution, time_ms, integration, name)) WITHOUT ROWID;
             INSERT INTO meta VALUES ('not_before_ms', 1);
             INSERT INTO used VALUES ('a', 9999999999999);
             INSERT INTO sections VALUES ('shop', '{\"hosts\": [\"shop.example.org\"]}');
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }
    let db = open(&e, 10, T);
    assert_eq!(take(&db, "a", T + 1, T + 3000), Err(Reason::Used));
    assert!(db.sections().unwrap().contains_key("shop"));
    assert!(db.changes(None, 10, T).unwrap().is_empty());
}

#[test]
fn a_database_of_layout_3_learns_who_made_a_setup_link() {
    let e = Env::new(CONFIG);
    drop(open(&e, 10, T));
    {
        // what version 3 looked like: no persons, setup codes without `made_by`
        let old = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
        old.execute_batch(
            "DROP TABLE persons; DROP TABLE options; DROP TABLE secrets; DROP TABLE agent_keys;
             ALTER TABLE passkeys DROP COLUMN person_id;
             DROP TABLE sessions;
             CREATE TABLE sessions (token_hash TEXT PRIMARY KEY, passkey_id TEXT NOT NULL,
                 created_ms INTEGER NOT NULL, seen_ms INTEGER NOT NULL) WITHOUT ROWID;
             DROP TABLE setup_codes;
             CREATE TABLE setup_codes (code_hash TEXT PRIMARY KEY, expires_ms INTEGER NOT NULL)
                 WITHOUT ROWID;
             PRAGMA user_version = 3;",
        )
        .unwrap();
    }
    let db = open(&e, 10, T);
    let author = service::db::Author {
        actor: "operator".into(),
        via: "cli",
    };
    let anyone = service::db::access::CodeFor {
        person_id: None,
        name: None,
    };
    db.add_setup_code("digest", T + 900_000, &anyone, &author, T)
        .unwrap();
    assert!(db.setup_code("digest", T + 1).unwrap().is_some());
}

#[test]
fn a_stored_rate_threshold_is_kept_under_its_new_name() {
    let e = Env::new(CONFIG);
    drop(open(&e, 10, T));
    {
        // written by an earlier program: the threshold was called `reject_at`
        let old = rusqlite::Connection::open(e.path("torwache.db")).unwrap();
        old.execute_batch(
            "INSERT INTO sections VALUES
                 ('shop', '{\"rate\": {\"raise_at\": 5, \"reject_at\": 9}}');
             INSERT INTO sections VALUES ('blog', '{\"hosts\": [\"blog.example.org\"]}');",
        )
        .unwrap();
    }
    let db = open(&e, 10, T);
    let sections = db.sections().unwrap();
    assert_eq!(
        sections["shop"],
        serde_json::json!({"rate": {"raise_at": 5, "slow_at": 9}})
    );
    assert_eq!(
        sections["blog"],
        serde_json::json!({"hosts": ["blog.example.org"]})
    );
}
