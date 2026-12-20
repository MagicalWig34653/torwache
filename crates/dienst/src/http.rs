//! Die API unter `/v1/` und `healthz`; die Zähler auf einer eigenen, nicht öffentlichen Adresse.
//! Es werden weder IPs noch Secrets protokolliert.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{from_fn_with_state, map_response};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use pruefung::Grund;
use pruefung::einstellungen::Netz;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::{Ablehnung, Anfrage, Dienst};

const ANFRAGE_HOECHSTENS: usize = 16 * 1024;

pub fn jetzt_ms() -> u64 {
    let seit = SystemTime::now().duration_since(UNIX_EPOCH);
    seit.map_or(0, |d| d.as_millis() as u64)
}

#[derive(Clone)]
struct Zustand {
    dienst: Arc<Dienst>,
    /// Nur deren `X-Forwarded-For` gilt.
    proxys: Arc<[Netz]>,
}

pub fn api(dienst: Arc<Dienst>, proxys: Vec<Netz>) -> Router {
    let zustand = Zustand {
        dienst,
        proxys: proxys.into(),
    };
    // nur diese Wege ruft ein Browser auf
    let browser = Router::new()
        .route("/v1/challenge", post(challenge).options(vorab))
        .route("/v1/solve", post(solve).options(vorab))
        .route_layer(from_fn_with_state(zustand.clone(), cors));
    Router::new()
        .route("/v1/verify", post(verify))
        .route("/healthz", get(healthz))
        .merge(browser)
        .layer(DefaultBodyLimit::max(ANFRAGE_HOECHSTENS))
        .layer(map_response(nicht_speichern))
        .with_state(zustand)
}

pub fn zaehler(dienst: Arc<Dienst>) -> Router {
    Router::new().route(
        "/zaehler",
        get(move || std::future::ready(Json(dienst.zaehler()))),
    )
}

async fn nicht_speichern(mut antwort: Response) -> Response {
    antwort
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    antwort
}

async fn cors(
    State(z): State<Zustand>,
    anfrage: axum::extract::Request,
    weiter: axum::middleware::Next,
) -> Response {
    let origin = anfrage.headers().get(header::ORIGIN).cloned();
    let mut antwort = weiter.run(anfrage).await;
    let kopf = antwort.headers_mut();
    kopf.insert(header::VARY, HeaderValue::from_static("origin"));
    if let Some(origin) = origin
        && origin.to_str().is_ok_and(|o| z.dienst.erlaubter_origin(o))
    {
        kopf.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        kopf.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static("retry-after"),
        );
    }
    antwort
}

async fn vorab() -> impl IntoResponse {
    (
        StatusCode::NO_CONTENT,
        [
            (header::ACCESS_CONTROL_ALLOW_METHODS, "POST"),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type"),
            (header::ACCESS_CONTROL_MAX_AGE, "600"),
        ],
    )
}

fn grund(status: StatusCode, kennung: &str) -> Response {
    (status, Json(json!({ "reason": kennung }))).into_response()
}

fn lies<T: DeserializeOwned>(koerper: &[u8]) -> Result<T, Response> {
    serde_json::from_slice(koerper).map_err(|_| grund(StatusCode::BAD_REQUEST, "bad_request"))
}

/// Die Adresse des Besuchers: von rechts durch die eingetragenen Proxys, alles links davon kann
/// der Besucher selbst geschrieben haben.
fn besucher(proxys: &[Netz], gegenstelle: IpAddr, kopf: &HeaderMap) -> IpAddr {
    let vertraut = |ip: IpAddr| proxys.iter().any(|netz| netz.enthaelt(ip));
    let mut ip = gegenstelle.to_canonical();
    let kette: Vec<&str> = kopf
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|wert| wert.to_str().ok())
        .flat_map(|wert| wert.split(','))
        .collect();
    for eintrag in kette.iter().rev() {
        if !vertraut(ip) {
            break;
        }
        let Ok(davor) = eintrag.trim().parse::<IpAddr>() else {
            break;
        };
        ip = davor.to_canonical();
    }
    ip
}

#[derive(Deserialize)]
struct ChallengeAnfrage {
    sitekey: String,
    action: String,
    #[serde(default)]
    automation: bool,
}

async fn challenge(
    State(z): State<Zustand>,
    ConnectInfo(gegenstelle): ConnectInfo<SocketAddr>,
    kopf: HeaderMap,
    koerper: Bytes,
) -> Response {
    let a: ChallengeAnfrage = match lies(&koerper) {
        Ok(a) => a,
        Err(antwort) => return antwort,
    };
    let anfrage = Anfrage {
        sitekey: &a.sitekey,
        action: &a.action,
        automation: a.automation,
    };
    let origin = kopf.get(header::ORIGIN).and_then(|o| o.to_str().ok());
    let ip = besucher(&z.proxys, gegenstelle.ip(), &kopf);
    match z.dienst.aufgabe(&anfrage, origin, ip, jetzt_ms()) {
        Ok(a) => Json(json!({ "challenge": a.challenge, "bits": a.bits })).into_response(),
        Err(Ablehnung::UnbekannterSitekey) => grund(StatusCode::BAD_REQUEST, "bad_sitekey"),
        Err(Ablehnung::FalscherOrigin) => grund(StatusCode::FORBIDDEN, "bad_origin"),
        Err(Ablehnung::UngueltigeAnfrage) => grund(StatusCode::BAD_REQUEST, "bad_request"),
        Err(Ablehnung::Rate { retry_after_s }) => (
            [(header::RETRY_AFTER, retry_after_s.to_string())],
            grund(StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct SolveAnfrage {
    challenge: String,
    nonce: u64,
}

async fn solve(
    State(z): State<Zustand>,
    ConnectInfo(gegenstelle): ConnectInfo<SocketAddr>,
    kopf: HeaderMap,
    koerper: Bytes,
) -> Response {
    let a: SolveAnfrage = match lies(&koerper) {
        Ok(a) => a,
        Err(antwort) => return antwort,
    };
    let ip = besucher(&z.proxys, gegenstelle.ip(), &kopf);
    match z.dienst.loese(&a.challenge, a.nonce, ip, jetzt_ms()) {
        Ok(token) => Json(json!({ "token": token })).into_response(),
        Err(g) => grund(StatusCode::BAD_REQUEST, g.kennung()),
    }
}

#[derive(Deserialize)]
struct VerifyAnfrage {
    secret: String,
    token: String,
    action: String,
}

async fn verify(State(z): State<Zustand>, koerper: Bytes) -> Response {
    let a: VerifyAnfrage = match lies(&koerper) {
        Ok(a) => a,
        Err(antwort) => return antwort,
    };
    // schreibt und synchronisiert die Verbrauchsdatei, darum nicht im Netzwerk-Faden
    let ergebnis = tokio::task::spawn_blocking(move || {
        z.dienst.pruefe(&a.secret, &a.token, &a.action, jetzt_ms())
    })
    .await;
    match ergebnis.unwrap_or(Err(Grund::NichtVerfuegbar)) {
        Ok(b) => Json(json!({
            "success": true,
            "hostname": b.hostname,
            "action": b.action,
            "issued_at": b.ausgestellt_ms,
        }))
        .into_response(),
        Err(g) => {
            let status = if g == Grund::NichtVerfuegbar {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            };
            (
                status,
                Json(json!({ "success": false, "reason": g.kennung() })),
            )
                .into_response()
        }
    }
}

async fn healthz(State(z): State<Zustand>) -> impl IntoResponse {
    let mut health = json!(z.dienst.gesund());
    let lists: serde_json::Map<_, _> = z
        .dienst
        .list_status(jetzt_ms())
        .into_iter()
        .map(|l| {
            let status = json!({"state": l.state, "age_hours": l.age_hours, "entries": l.entries});
            (l.name.to_string(), status)
        })
        .collect();
    if !lists.is_empty() {
        health["ip_listen"] = lists.into();
    }
    Json(health)
}
