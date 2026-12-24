//! The core of torwache: challenge, solution, token, settings, rate, IP lists and counts.
//! No network and no database of its own: a host system (or the service) brings a [`Store`].
//!
//! Challenge and token have the form `base64url(JSON).base64url(HMAC-SHA-256)`. The signature
//! covers `"<kind>.<first part>"`, so that a challenge never counts as a token. All times are
//! milliseconds since 1970; the caller supplies the clock and the randomness. Fixed examples,
//! which the widget uses too, are in `testvectors/protocol.json`.

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

/// Standalone script, also served by hosts embedding the library.
pub const WIDGET: &str = include_str!("../widget/api.js");

mod browser;
mod guard;
pub mod ip_list;
mod names;
mod rate;
mod rejections;
pub mod settings;
mod statistics;

pub use browser::BrowserAnswer;
pub use guard::{Guard, Issued, ListStatus, Rejection, Request, SECRET_MIN, Settings};
pub use names::{Kind, NAMES, Name, describe};
pub use rejections::{
    OTHER, RejectedCount, RejectionQuery, RejectionStep, Rejections, Submission,
};
pub use statistics::{
    Count, DAY_MS, HOUR_MS, IntegrationStatistics, Resolution, Slot, Statistics, StatisticsError,
    StatisticsQuery,
};

/// What the host system keeps for the core.
pub trait Store: Send + Sync {
    /// Marks a challenge as used, in one step: it is accepted at most once. The mark must
    /// survive a restart and may be forgotten after `until_ms`. A store that cannot tell what
    /// was used before `challenge_ms` answers [`Reason::BeforeStart`]; one that cannot write
    /// answers [`Reason::Unavailable`].
    fn consume(
        &self,
        id: &str,
        challenge_ms: u64,
        until_ms: u64,
        now_ms: u64,
    ) -> Result<(), Reason>;

    /// Adds what was counted to the history: rows with the same integration, name, resolution
    /// and time add up. A host without statistics leaves out this and the next two.
    fn add(&self, counts: &[Count]) -> Result<(), String> {
        let _ = counts;
        Ok(())
    }

    /// The rows of one resolution whose slot starts in `from_ms..to_ms`, in any order.
    fn counts(
        &self,
        resolution: Resolution,
        from_ms: u64,
        to_ms: u64,
    ) -> Result<Vec<Count>, String> {
        let _ = (resolution, from_ms, to_ms);
        Ok(Vec::new())
    }

    /// Forgets the rows of one resolution whose slot starts before `before_ms`.
    fn forget_counts(&self, resolution: Resolution, before_ms: u64) -> Result<(), String> {
        let _ = (resolution, before_ms);
        Ok(())
    }

    /// Adds rejections by website and form: rows that agree in everything but the number add up.
    /// A host that does not show them leaves out this and the next two.
    fn add_rejections(&self, rows: &[RejectedCount]) -> Result<(), String> {
        let _ = rows;
        Ok(())
    }

    /// The rows whose day starts in `from_ms..to_ms`, in any order.
    fn rejections(&self, from_ms: u64, to_ms: u64) -> Result<Vec<RejectedCount>, String> {
        let _ = (from_ms, to_ms);
        Ok(Vec::new())
    }

    /// Forgets the rows whose day starts before `before_ms`.
    fn forget_rejections(&self, before_ms: u64) -> Result<(), String> {
        let _ = before_ms;
        Ok(())
    }
}

const CHALLENGE_VALID_MS: u64 = 300_000;
const TOKEN_VALID_MS: u64 = 300_000;

/// Why something was rejected. Only [`Reason::code`] leaves the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Expired,
    Used,
    BadSignature,
    WrongAction,
    BadSecret,
    /// From before the store began to remember what was used.
    BeforeStart,
    TooEarly,
    BadSolution,
    /// Store not writable or full: no verdict about the token.
    Unavailable,
}

impl Reason {
    pub const ALL: [Reason; 9] = [
        Reason::Expired,
        Reason::Used,
        Reason::BadSignature,
        Reason::WrongAction,
        Reason::BadSecret,
        Reason::BeforeStart,
        Reason::TooEarly,
        Reason::BadSolution,
        Reason::Unavailable,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Reason::Expired => "expired",
            Reason::Used => "used",
            Reason::BadSignature => "bad_signature",
            Reason::WrongAction => "wrong_action",
            Reason::BadSecret => "bad_secret",
            Reason::BeforeStart => "before_start",
            Reason::TooEarly => "too_early",
            Reason::BadSolution => "bad_solution",
            Reason::Unavailable => "unavailable",
        }
    }
}

/// What goes into a new challenge. `bits` and `min_age_ms` come from the settings of the
/// integration; `min_age_ms = 0` means off.
pub struct ChallengeSpec<'a> {
    pub sitekey: &'a str,
    pub action: &'a str,
    pub host: &'a str,
    /// Id of the form on the page, empty if it has none.
    pub form: &'a str,
    pub bits: u8,
    pub min_age_ms: u64,
}

/// Details of an accepted token.
#[derive(Debug)]
pub struct Confirmation {
    /// False if the integration is switched off: the answer is yes without a check.
    pub checked: bool,
    pub hostname: String,
    pub action: String,
    /// Id of the form, empty if the embed names none.
    pub form: String,
    /// When the token was issued.
    pub issued_ms: u64,
}

// The short field names and their order are part of the test vectors.
#[derive(Serialize, Deserialize)]
struct Challenge {
    r: String,
    s: String,
    a: String,
    h: String,
    b: u8,
    m: u64,
    t: u64,
    e: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    f: String,
}

#[derive(Serialize, Deserialize)]
struct Token {
    /// Random value of the challenge: a solved challenge is accepted at most once.
    r: String,
    s: String,
    a: String,
    h: String,
    /// Issue time of the challenge.
    t: u64,
    i: u64,
    e: u64,
    /// How long `r` stays in the used list: longer than any token of this challenge is valid.
    l: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    f: String,
}

/// What a genuine challenge or token says about the place it comes from.
struct Place {
    sitekey: String,
    host: String,
    form: String,
    action: String,
}

/// Leading zero bits of SHA-256 over `"<challenge>:<nonce>"`.
pub fn leading_zero_bits(challenge: &str, nonce: u64) -> u32 {
    let hash = Sha256::digest(format!("{challenge}:{nonce}"));
    let mut bits = 0;
    for byte in hash {
        bits += byte.leading_zeros();
        if byte != 0 {
            break;
        }
    }
    bits
}

/// Signing key of the service.
pub struct SigningKey(Hmac<Sha256>);

impl SigningKey {
    /// `None` if the key is shorter than 32 bytes.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 32 {
            return None;
        }
        Hmac::new_from_slice(bytes).ok().map(Self)
    }

    /// Issues a challenge. `random` must be new and unpredictable for every challenge.
    pub fn challenge(&self, spec: &ChallengeSpec, random: [u8; 16], now_ms: u64) -> String {
        let challenge = Challenge {
            r: random.iter().map(|b| format!("{b:02x}")).collect(),
            s: spec.sitekey.into(),
            a: spec.action.into(),
            h: spec.host.into(),
            b: spec.bits,
            m: spec.min_age_ms,
            t: now_ms,
            e: now_ms + CHALLENGE_VALID_MS,
            f: spec.form.into(),
        };
        self.sign("challenge", &challenge)
    }

    /// Which integration the challenge was issued for; `None` for a bad signature.
    pub fn sitekey_of(&self, challenge: &str) -> Option<String> {
        self.read::<Challenge>("challenge", challenge)
            .ok()
            .map(|c| c.s)
    }

    /// Checks the solution and issues the token.
    pub fn solve(&self, challenge: &str, nonce: u64, now_ms: u64) -> Result<String, Reason> {
        let c: Challenge = self.read("challenge", challenge)?;
        if now_ms >= c.e {
            return Err(Reason::Expired);
        }
        if now_ms < c.t + c.m {
            return Err(Reason::TooEarly);
        }
        if leading_zero_bits(challenge, nonce) < u32::from(c.b) {
            return Err(Reason::BadSolution);
        }
        let token = Token {
            r: c.r,
            s: c.s,
            a: c.a,
            h: c.h,
            t: c.t,
            i: now_ms,
            e: now_ms + TOKEN_VALID_MS,
            l: c.e + TOKEN_VALID_MS,
            f: c.f,
        };
        Ok(self.sign("token", &token))
    }

    /// Checks a token and consumes it. Only an accepted token is consumed.
    ///
    /// `secret_of` returns the secret of the integration for the `sitekey` in the token.
    /// With no expected action (siteverify), the caller must check the returned action.
    pub fn redeem<'s, 'a>(
        &self,
        token: &str,
        secret: &[u8],
        action: impl Into<Option<&'a str>>,
        secret_of: impl Fn(&str) -> Option<&'s [u8]>,
        used: &dyn Store,
        now_ms: u64,
    ) -> Result<Confirmation, Reason> {
        let t: Token = self.read("token", token)?;
        if !secret_of(&t.s).is_some_and(|expected| self.equal(secret, expected)) {
            return Err(Reason::BadSecret);
        }
        if action.into().is_some_and(|expected| t.a != expected) {
            return Err(Reason::WrongAction);
        }
        if now_ms >= t.e {
            return Err(Reason::Expired);
        }
        used.consume(&t.r, t.t, t.l, now_ms)?;
        Ok(Confirmation {
            hostname: t.h,
            action: t.a,
            form: t.f,
            issued_ms: t.i,
            checked: true,
        })
    }

    fn challenge_place(&self, challenge: &str) -> Option<Place> {
        let c: Challenge = self.read("challenge", challenge).ok()?;
        Some(Place {
            sitekey: c.s,
            host: c.h,
            form: c.f,
            action: c.a,
        })
    }

    /// Of a genuine token, without consuming it.
    fn token_place(&self, token: &str) -> Option<Place> {
        let t: Token = self.read("token", token).ok()?;
        Some(Place {
            sitekey: t.s,
            host: t.h,
            form: t.f,
            action: t.a,
        })
    }

    fn mac(&self, data: &[&[u8]]) -> Hmac<Sha256> {
        let mut mac = self.0.clone();
        for part in data {
            mac.update(part);
        }
        mac
    }

    /// Comparison in constant time.
    fn equal(&self, a: &[u8], b: &[u8]) -> bool {
        let expected = self.mac(&[b]).finalize().into_bytes();
        self.mac(&[a]).verify_slice(&expected).is_ok()
    }

    fn sign(&self, kind: &str, data: &impl Serialize) -> String {
        let json = serde_json::to_vec(data).expect("only strings and numbers");
        let body = B64.encode(json);
        let mac = self.mac(&[kind.as_bytes(), b".", body.as_bytes()]);
        format!("{body}.{}", B64.encode(mac.finalize().into_bytes()))
    }

    fn read<T: DeserializeOwned>(&self, kind: &str, signed: &str) -> Result<T, Reason> {
        let bad = Reason::BadSignature;
        let (body, signature) = signed.split_once('.').ok_or(bad)?;
        let signature = B64.decode(signature).map_err(|_| bad)?;
        self.mac(&[kind.as_bytes(), b".", body.as_bytes()])
            .verify_slice(&signature)
            .map_err(|_| bad)?;
        let json = B64.decode(body).map_err(|_| bad)?;
        serde_json::from_slice(&json).map_err(|_| bad)
    }
}
