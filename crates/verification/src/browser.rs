//! The two requests of the widget, as JSON in and out, so that the service and every host system
//! answer alike. The host only adds CORS and `Retry-After`.

use std::net::IpAddr;

use serde::Deserialize;
use serde_json::json;

use crate::{Guard, Rejection, Request};

/// Status, JSON body and, with 429, the seconds for `Retry-After`.
#[derive(Debug, PartialEq, Eq)]
pub struct BrowserAnswer {
    pub status: u16,
    pub body: String,
    pub retry_after_s: Option<u64>,
}

fn reason(status: u16, code: &str) -> BrowserAnswer {
    BrowserAnswer {
        status,
        body: json!({ "reason": code }).to_string(),
        retry_after_s: None,
    }
}

#[derive(Deserialize)]
struct ChallengeBody {
    sitekey: String,
    action: String,
    #[serde(default)]
    automation: bool,
}

#[derive(Deserialize)]
struct SolveBody {
    challenge: String,
    nonce: u64,
}

impl Guard {
    /// `POST …/v1/challenge`: `{sitekey, action, automation?}` → `{challenge, bits, min_age_ms}`.
    pub fn browser_challenge(
        &self,
        body: &[u8],
        origin: Option<&str>,
        ip: IpAddr,
        now_ms: u64,
    ) -> BrowserAnswer {
        let Ok(b) = serde_json::from_slice::<ChallengeBody>(body) else {
            return reason(400, "bad_request");
        };
        let request = Request {
            sitekey: &b.sitekey,
            action: &b.action,
            automation: b.automation,
        };
        match self.challenge(&request, origin, ip, now_ms) {
            Ok(i) => BrowserAnswer {
                status: 200,
                body:
                    json!({ "challenge": i.challenge, "bits": i.bits, "min_age_ms": i.min_age_ms })
                        .to_string(),
                retry_after_s: None,
            },
            Err(Rejection::UnknownSitekey) => reason(400, "bad_sitekey"),
            Err(Rejection::BadOrigin) => reason(403, "bad_origin"),
            Err(Rejection::BadRequest) => reason(400, "bad_request"),
            Err(Rejection::Rate { retry_after_s }) => BrowserAnswer {
                retry_after_s: Some(retry_after_s),
                ..reason(429, "rate_limited")
            },
        }
    }

    /// `POST …/v1/solve`: `{challenge, nonce}` → `{token}`.
    pub fn browser_solve(&self, body: &[u8], ip: IpAddr, now_ms: u64) -> BrowserAnswer {
        let Ok(b) = serde_json::from_slice::<SolveBody>(body) else {
            return reason(400, "bad_request");
        };
        match self.solve(&b.challenge, b.nonce, ip, now_ms) {
            Ok(token) => BrowserAnswer {
                status: 200,
                body: json!({ "token": token }).to_string(),
                retry_after_s: None,
            },
            Err(r) => reason(400, r.code()),
        }
    }
}
