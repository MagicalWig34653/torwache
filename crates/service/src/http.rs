//! The API under `/v1/` and `healthz`; the counters on a separate, non-public address.
//! Neither IPs nor secrets are logged.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, State};
use axum::extract::{Form, FromRequest, Multipart, Request as HttpRequest};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{from_fn_with_state, map_response};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use verification::settings::Network;
use verification::{Confirmation, Reason};

use crate::{Rejection, Request, Service};

const MAX_REQUEST: usize = 16 * 1024;

pub fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_millis() as u64)
}

#[derive(Clone)]
struct AppState {
    service: Arc<Service>,
    /// Only their `X-Forwarded-For` counts.
    proxies: Arc<[Network]>,
}

pub fn api(service: Arc<Service>, proxies: Vec<Network>) -> Router {
    let state = AppState {
        service,
        proxies: proxies.into(),
    };
    // only these routes are called by a browser
    let browser = Router::new()
        .route("/v1/challenge", post(challenge).options(preflight))
        .route("/v1/solve", post(solve).options(preflight))
        .route_layer(from_fn_with_state(state.clone(), cors));
    Router::new()
        .route("/v1/verify", post(verify))
        .route(
            "/turnstile/v0/api.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    verification::WIDGET,
                )
            }),
        )
        .route("/turnstile/v0/siteverify", post(siteverify))
        .route("/healthz", get(healthz))
        .merge(browser)
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .layer(map_response(no_store))
        .with_state(state)
}

pub fn counters(service: Arc<Service>) -> Router {
    Router::new().route(
        "/counters",
        get(move || std::future::ready(Json(service.counters()))),
    )
}

async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn cors(
    State(app): State<AppState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let origin = request.headers().get(header::ORIGIN).cloned();
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::VARY, HeaderValue::from_static("origin"));
    if let Some(origin) = origin
        && origin.to_str().is_ok_and(|o| app.service.allowed_origin(o))
    {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static("retry-after"),
        );
    }
    response
}

async fn preflight() -> impl IntoResponse {
    (
        StatusCode::NO_CONTENT,
        [
            (header::ACCESS_CONTROL_ALLOW_METHODS, "POST"),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type"),
            (header::ACCESS_CONTROL_MAX_AGE, "600"),
        ],
    )
}

fn reason(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({ "reason": code }))).into_response()
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|_| reason(StatusCode::BAD_REQUEST, "bad_request"))
}

/// The visitor's address: from the right through the configured proxies, everything left of that
/// may have been written by the visitor.
fn visitor(proxies: &[Network], peer: IpAddr, headers: &HeaderMap) -> IpAddr {
    let trusted = |ip: IpAddr| proxies.iter().any(|net| net.contains(ip));
    let mut ip = peer.to_canonical();
    let chain: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .collect();
    for entry in chain.iter().rev() {
        if !trusted(ip) {
            break;
        }
        let Ok(previous) = entry.trim().parse::<IpAddr>() else {
            break;
        };
        ip = previous.to_canonical();
    }
    ip
}

#[derive(Deserialize)]
struct ChallengeBody {
    sitekey: String,
    action: String,
    #[serde(default)]
    automation: bool,
}

async fn challenge(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let b: ChallengeBody = match parse(&body) {
        Ok(b) => b,
        Err(response) => return response,
    };
    let request = Request {
        sitekey: &b.sitekey,
        action: &b.action,
        automation: b.automation,
    };
    let origin = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok());
    let ip = visitor(&app.proxies, peer.ip(), &headers);
    match app.service.challenge(&request, origin, ip, now_ms()) {
        Ok(i) => {
            Json(json!({ "challenge": i.challenge, "bits": i.bits, "min_age_ms": i.min_age_ms }))
                .into_response()
        }
        Err(Rejection::UnknownSitekey) => reason(StatusCode::BAD_REQUEST, "bad_sitekey"),
        Err(Rejection::BadOrigin) => reason(StatusCode::FORBIDDEN, "bad_origin"),
        Err(Rejection::BadRequest) => reason(StatusCode::BAD_REQUEST, "bad_request"),
        Err(Rejection::Rate { retry_after_s }) => (
            [(header::RETRY_AFTER, retry_after_s.to_string())],
            reason(StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct SolveBody {
    challenge: String,
    nonce: u64,
}

async fn solve(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let b: SolveBody = match parse(&body) {
        Ok(b) => b,
        Err(response) => return response,
    };
    let ip = visitor(&app.proxies, peer.ip(), &headers);
    match app.service.solve(&b.challenge, b.nonce, ip, now_ms()) {
        Ok(token) => Json(json!({ "token": token })).into_response(),
        Err(r) => reason(StatusCode::BAD_REQUEST, r.code()),
    }
}

#[derive(Deserialize)]
struct VerifyBody {
    secret: String,
    token: String,
    action: String,
}

async fn verify(State(app): State<AppState>, body: Bytes) -> Response {
    let b: VerifyBody = match parse(&body) {
        Ok(b) => b,
        Err(response) => return response,
    };
    match redeem(app, b.secret, b.token, Some(b.action)).await {
        Ok(b) => Json(json!({
            "success": true,
            "hostname": b.hostname,
            "action": b.action,
            "issued_at": b.issued_ms,
        }))
        .into_response(),
        Err(r) => {
            let status = if r == Reason::Unavailable {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            };
            (
                status,
                Json(json!({ "success": false, "reason": r.code() })),
            )
                .into_response()
        }
    }
}

async fn healthz(State(app): State<AppState>) -> impl IntoResponse {
    let mut health = json!(app.service.health());
    let lists: serde_json::Map<_, _> = app
        .service
        .list_status(now_ms())
        .into_iter()
        .map(|l| {
            let status = json!({"state": l.state, "age_hours": l.age_hours, "entries": l.entries});
            (l.name.to_string(), status)
        })
        .collect();
    if !lists.is_empty() {
        health["ip_lists"] = lists.into();
    }
    Json(health)
}

// Both endpoints consume through one used list. Keep the file sync off the network thread.
async fn redeem(
    app: AppState,
    secret: String,
    token: String,
    action: Option<String>,
) -> Result<Confirmation, Reason> {
    tokio::task::spawn_blocking(move || {
        app.service
            .verify(&secret, &token, action.as_deref(), now_ms())
    })
    .await
    .unwrap_or(Err(Reason::Unavailable))
}

#[derive(Default, Deserialize)]
struct Siteverify {
    secret: Option<String>,
    response: Option<String>,
}

impl Siteverify {
    async fn read(request: HttpRequest) -> Option<Self> {
        let content_type = request.headers().get(header::CONTENT_TYPE)?.to_str().ok()?;
        match content_type.split(';').next()?.trim() {
            "application/json" => Json::from_request(request, &()).await.ok().map(|Json(b)| b),
            "application/x-www-form-urlencoded" => {
                Form::from_request(request, &()).await.ok().map(|Form(b)| b)
            }
            "multipart/form-data" => {
                let mut form = Multipart::from_request(request, &()).await.ok()?;
                let mut body = Self::default();
                while let Some(field) = form.next_field().await.ok()? {
                    let target = match field.name()? {
                        "secret" => &mut body.secret,
                        "response" => &mut body.response,
                        _ => continue,
                    };
                    if target.replace(field.text().await.ok()?).is_some() {
                        return None;
                    }
                }
                Some(body)
            }
            _ => None,
        }
    }
}

async fn siteverify(State(app): State<AppState>, request: HttpRequest) -> Response {
    let error = |code: &str| {
        let status = if code == "internal-error" {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::OK
        };
        (
            status,
            Json(json!({"success": false, "error-codes": [code]})),
        )
            .into_response()
    };
    let Some(body) = Siteverify::read(request).await else {
        return error("bad-request");
    };
    let Some(secret) = body.secret.filter(|s| !s.is_empty()) else {
        return error("missing-input-secret");
    };
    let token = body.response.unwrap_or_default();
    let missing = token.is_empty();
    match redeem(app, secret, token, None).await {
        Ok(b) => Json(json!({
            "success": true, "error-codes": [], "hostname": b.hostname, "action": b.action,
        }))
        .into_response(),
        Err(_) if missing => error("missing-input-response"),
        Err(reason) => error(match reason {
            Reason::BadSecret => "invalid-input-secret",
            Reason::Used | Reason::Expired => "timeout-or-duplicate",
            Reason::Unavailable => "internal-error",
            _ => "invalid-input-response",
        }),
    }
}
