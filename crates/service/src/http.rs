//! The public API under `/v1/`, the Turnstile paths and `healthz`. Neither IPs nor secrets are
//! logged.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
use sha2::{Digest, Sha256};
use verification::settings::Network;
use verification::{Confirmation, Reason};

use crate::Service;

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
    /// When the last warning about an unlisted proxy was written.
    proxy_warned: Arc<Mutex<Option<Instant>>>,
}

const PROXY_WARNING_EVERY: Duration = Duration::from_secs(3600);

impl AppState {
    /// The visitor's address. Warns (at most once an hour) when `X-Forwarded-For` arrives from a
    /// connection that is not a listed proxy: the header is then ignored, and behind a proxy
    /// every visitor would look like the proxy.
    fn visitor(&self, peer: IpAddr, headers: &HeaderMap) -> IpAddr {
        let ip = visitor(&self.proxies, peer, headers);
        let listed = self
            .proxies
            .iter()
            .any(|net| net.contains(peer.to_canonical()));
        if !listed && headers.contains_key("x-forwarded-for") {
            let mut last = self
                .proxy_warned
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if last.is_none_or(|t| t.elapsed() >= PROXY_WARNING_EVERY) {
                *last = Some(Instant::now());
                eprintln!("{}", proxy_warning(peer));
            }
        }
        ip
    }
}

/// The address of the connection is named only if it is not a public one: with a service that
/// is reached directly it would be a visitor, and no visitor address is logged.
fn proxy_warning(peer: IpAddr) -> String {
    let local = match peer.to_canonical() {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local(),
    };
    let from = if local {
        peer.to_canonical().to_string()
    } else {
        "a public address".into()
    };
    format!(
        "X-Forwarded-For from {from} is ignored. Is this the reverse proxy, and is it listed in \
         TORWACHE_PROXIES? Otherwise every visitor looks like one visitor and is rate limited together."
    )
}

pub fn api(service: Arc<Service>, proxies: Vec<Network>) -> Router {
    let state = AppState {
        service,
        proxies: proxies.into(),
        proxy_warned: Arc::default(),
    };
    // only these routes are called by a browser
    let browser = Router::new()
        .route("/v1/challenge", post(challenge).options(preflight))
        .route("/v1/solve", post(solve).options(preflight))
        .route_layer(from_fn_with_state(state.clone(), cors));
    // what a visitor's browser asks for is served only under an entered, active domain; the
    // calls of the operator's server and the health check do not depend on the host name
    let visitors = Router::new()
        .route("/turnstile/v0/api.js", get(widget))
        .merge(browser)
        .route_layer(from_fn_with_state(state.clone(), only_domains));
    Router::new()
        .route("/v1/verify", post(verify))
        .route("/turnstile/v0/siteverify", post(siteverify))
        .route("/healthz", get(healthz))
        .merge(visitors)
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .layer(map_response(no_store))
        .with_state(state)
}

/// `421`: this server does not answer for the host name the browser asked for.
async fn only_domains(
    State(app): State<AppState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .or_else(|| request.uri().authority().map(|a| a.to_string()))
        .unwrap_or_default();
    if app.service.serves_host(&host) {
        return next.run(request).await;
    }
    reason(StatusCode::MISDIRECTED_REQUEST, "unknown_domain")
}

/// Nothing is cached unless a route says so (only the widget script does).
pub(crate) async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    response
}

/// The widget script. Visitors may keep it for an hour; a new version reaches them after that at
/// the latest, and an unchanged one costs only a `304`.
async fn widget(headers: HeaderMap) -> Response {
    static ETAG: OnceLock<String> = OnceLock::new();
    let etag = ETAG.get_or_init(|| {
        let digest = Sha256::digest(verification::WIDGET.as_bytes());
        let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        format!("\"{hex}\"")
    });
    let known = headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|v| v.trim().trim_start_matches("W/"))
        .any(|v| v == etag || v == "*");
    let common = [
        (header::CACHE_CONTROL, "public, max-age=3600"),
        (header::ETAG, etag.as_str()),
    ];
    if known {
        return (StatusCode::NOT_MODIFIED, common).into_response();
    }
    (
        common,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        verification::WIDGET,
    )
        .into_response()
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
    // split as bytes: one unreadable entry must not hide the ones the proxies appended to its right
    let chain: Vec<&[u8]> = headers
        .get_all("x-forwarded-for")
        .iter()
        .flat_map(|value| value.as_bytes().split(|b| *b == b','))
        .collect();
    for entry in chain.iter().rev() {
        if !trusted(ip) {
            break;
        }
        let text = std::str::from_utf8(entry).unwrap_or_default();
        let Ok(previous) = text.trim().parse::<IpAddr>() else {
            break;
        };
        ip = previous.to_canonical();
    }
    ip
}

fn answer(a: verification::BrowserAnswer) -> Response {
    let status = StatusCode::from_u16(a.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, [(header::CONTENT_TYPE, "application/json")], a.body).into_response()
}

async fn challenge(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok());
    let ip = app.visitor(peer.ip(), &headers);
    answer(app.service.browser_challenge(&body, origin, ip, now_ms()))
}

async fn solve(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let ip = app.visitor(peer.ip(), &headers);
    answer(app.service.browser_solve(&body, ip, now_ms()))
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
        Ok(b) => {
            let mut body = json!({
                "success": true,
                "hostname": b.hostname,
                "action": b.action,
                "issued_at": b.issued_ms,
            });
            // only there for a form with an id: otherwise the answer stays as it always was
            if !b.form.is_empty() {
                body["form"] = b.form.into();
            }
            Json(body).into_response()
        }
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
        .list_states(now_ms())
        .into_iter()
        .map(|(name, state)| (name.to_string(), state))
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

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};
    use verification::settings::Network;

    use super::{proxy_warning, visitor};

    fn nets(texts: &[&str]) -> Vec<Network> {
        texts.iter().map(|t| Network::parse(t).unwrap()).collect()
    }

    fn forwarded(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn the_visitor_address_is_found_behind_a_proxy_also_for_ipv6() {
        let ip = |text: &str| text.parse::<std::net::IpAddr>().unwrap();
        // IPv6 visitor, proxy reached over IPv4 (the usual case with Docker)
        let seen = visitor(
            &nets(&["172.18.0.0/16"]),
            ip("172.18.0.5"),
            &forwarded("2001:db8:aa::5"),
        );
        assert_eq!(seen, ip("2001:db8:aa::5"));
        // proxy and visitor both IPv6, the proxy's own network written as IPv6
        let seen = visitor(
            &nets(&["fd00::/8"]),
            ip("fd00::5"),
            &forwarded("2001:db8:aa::5"),
        );
        assert_eq!(seen, ip("2001:db8:aa::5"));
        // a dual-stack socket shows an IPv4 proxy as an IPv4-mapped address
        let seen = visitor(
            &nets(&["172.18.0.0/16"]),
            ip("::ffff:172.18.0.5"),
            &forwarded("2001:db8:aa::5"),
        );
        assert_eq!(seen, ip("2001:db8:aa::5"));
        // chain: a visitor-written entry on the left is not trusted, only the one the proxy added
        let seen = visitor(
            &nets(&["172.18.0.0/16"]),
            ip("172.18.0.5"),
            &forwarded("2001:db8:ff::1, 2001:db8:aa::5"),
        );
        assert_eq!(seen, ip("2001:db8:aa::5"));
        // an IPv6 peer that is not listed cannot name anyone else
        let seen = visitor(
            &nets(&["172.18.0.0/16"]),
            ip("2001:db8:bb::9"),
            &forwarded("2001:db8:aa::5"),
        );
        assert_eq!(seen, ip("2001:db8:bb::9"));
    }

    #[test]
    fn an_unreadable_byte_left_of_the_proxy_entry_does_not_hide_the_visitor() {
        let ip = |text: &str| text.parse::<std::net::IpAddr>().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_bytes(b"\x80, 198.51.100.7").unwrap(),
        );
        let seen = visitor(&nets(&["172.18.0.0/16"]), ip("172.18.0.5"), &headers);
        assert_eq!(seen, ip("198.51.100.7"));
    }

    #[test]
    fn the_warning_names_only_local_addresses() {
        let said = |ip: &str| proxy_warning(ip.parse().unwrap());
        assert!(said("172.18.0.5").contains("172.18.0.5"));
        assert!(said("::ffff:10.0.0.2").contains("10.0.0.2"));
        assert!(said("fd00::5").contains("fd00::5"));
        for public in ["203.0.113.9", "2001:db8::9"] {
            let text = said(public);
            assert!(!text.contains(public), "{text}");
            assert!(text.contains("a public address"), "{text}");
        }
    }
}
