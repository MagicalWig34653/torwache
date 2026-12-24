//! The two requests of the widget, as JSON in and out, so that the service and every host system
//! answer alike. The host only adds CORS and `Retry-After`.

use std::net::IpAddr;

use serde::Deserialize;
use serde_json::json;

use crate::{Guard, Rejection, Request};

/// Status and JSON body.
#[derive(Debug, PartialEq, Eq)]
pub struct BrowserAnswer {
    pub status: u16,
    pub body: String,
}

fn reason(status: u16, code: &str) -> BrowserAnswer {
    BrowserAnswer {
        status,
        body: json!({ "reason": code }).to_string(),
    }
}

#[derive(Deserialize)]
struct ChallengeBody {
    sitekey: String,
    action: String,
    #[serde(default)]
    automation: bool,
    form: Option<String>,
    #[serde(default)]
    retry: bool,
}

#[derive(Deserialize)]
struct SolveBody {
    challenge: String,
    nonce: u64,
    #[serde(default)]
    retry: bool,
}

impl Guard {
    /// `POST …/v1/challenge`: `{sitekey, action, automation?, form?, retry?}` → `{challenge, bits, min_age_ms, done_message?}`.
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
            form: b.form.as_deref().unwrap_or_default(),
            retry: b.retry,
        };
        match self.challenge(&request, origin, ip, now_ms) {
            Ok(i) => {
                let mut body =
                    json!({ "challenge": i.challenge, "bits": i.bits, "min_age_ms": i.min_age_ms });
                // only said when off: otherwise the answer stays as it always was
                if !i.done_message {
                    body["done_message"] = false.into();
                }
                BrowserAnswer {
                    status: 200,
                    body: body.to_string(),
                }
            }
            Err(Rejection::UnknownSitekey) => reason(400, "bad_sitekey"),
            Err(Rejection::BadOrigin) => reason(403, "bad_origin"),
            Err(Rejection::BadRequest) => reason(400, "bad_request"),
        }
    }

    /// `POST …/v1/solve`: `{challenge, nonce, retry?}` → `{token}`.
    pub fn browser_solve(&self, body: &[u8], ip: IpAddr, now_ms: u64) -> BrowserAnswer {
        let Ok(b) = serde_json::from_slice::<SolveBody>(body) else {
            return reason(400, "bad_request");
        };
        match self.solve_attempt(&b.challenge, b.nonce, ip, now_ms, b.retry) {
            Ok(token) => BrowserAnswer {
                status: 200,
                body: json!({ "token": token }).to_string(),
            },
            Err(r) => reason(400, r.code()),
        }
    }
}
