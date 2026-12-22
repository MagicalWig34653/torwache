//! The management API and MCP, on an address of their own and only with the admin token.

use std::path::Path;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, RawQuery, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{Next, from_fn_with_state, map_response};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::manage::{Failure, StatisticsQuery};
use crate::{Service, http, mcp, system_error};

const TOKEN_MIN: usize = 32;
const MAX_REQUEST: usize = 64 * 1024;

/// Digest of the admin token; the token itself is not kept.
pub type TokenDigest = [u8; 32];

/// `None` if there is no token file: then there is no management.
pub fn read_token(path: &Path) -> Result<Option<TokenDigest>, String> {
    let place = path.display();
    let content = match std::fs::read(path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(format!(
                "admin token {place} is not readable: {}",
                system_error(&e)
            ));
        }
    };
    let token = content.trim_ascii_end();
    if token.len() < TOKEN_MIN {
        return Err(format!(
            "admin token {place} has fewer than {TOKEN_MIN} characters"
        ));
    }
    Ok(Some(Sha256::digest(token).into()))
}

pub fn router(service: Arc<Service>, token: TokenDigest) -> Router {
    Router::new()
        .route("/admin/v1/integrations", get(overview))
        .route(
            "/admin/v1/integrations/{name}",
            get(integration)
                .patch(set_integration)
                .delete(remove_integration),
        )
        .route("/admin/v1/integrations/{name}/embed", get(embed))
        .route("/admin/v1/domains", get(domains))
        .route(
            "/admin/v1/domains/{name}",
            get(domain).put(add_domain).delete(remove_domain),
        )
        .route("/admin/v1/domains/{name}/check", post(check_domain))
        .route("/admin/v1/defaults", patch(set_defaults))
        .route("/admin/v1/stats", get(statistics))
        .route("/mcp", post(mcp::handle))
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .layer(from_fn_with_state(token, authorize))
        .layer(map_response(http::no_store))
        .with_state(service)
}

/// Digests are compared, so that the time of the comparison says nothing about the token.
async fn authorize(State(expected): State<TokenDigest>, request: Request, next: Next) -> Response {
    let given = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(|token| TokenDigest::from(Sha256::digest(token.as_bytes())));
    if given != Some(expected) {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            Json(json!({"error": "the admin token is missing or wrong"})),
        )
            .into_response();
    }
    next.run(request).await
}

/// The database and secret files are read and written off the network thread.
pub(crate) async fn run(
    service: Arc<Service>,
    work: impl FnOnce(&Service) -> Result<Value, Failure> + Send + 'static,
) -> Result<Value, Failure> {
    tokio::task::spawn_blocking(move || work(&service))
        .await
        .unwrap_or_else(|_| Err(Failure::Storage("the operation broke off".into())))
}

fn respond(result: Result<Value, Failure>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(failure) => {
            let status = match failure {
                Failure::NotFound(_) => StatusCode::NOT_FOUND,
                Failure::Invalid(_) => StatusCode::BAD_REQUEST,
                Failure::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (status, Json(json!({"error": failure.message()}))).into_response()
        }
    }
}

fn patch_of(body: &[u8]) -> Result<Value, Failure> {
    serde_json::from_slice(body).map_err(|_| Failure::Invalid("the body is not JSON".into()))
}

/// A change takes `dry_run` and nothing else: a misspelt preview must not save.
fn dry_run_of(query: Option<&str>) -> Result<bool, Failure> {
    match query.unwrap_or_default() {
        "" | "dry_run=false" => Ok(false),
        "dry_run=true" => Ok(true),
        _ => Err(Failure::Invalid(
            "unknown query parameter, only dry_run=true or dry_run=false; nothing was changed"
                .into(),
        )),
    }
}

async fn overview(State(service): State<Arc<Service>>) -> Response {
    respond(run(service, |s| s.overview(http::now_ms())).await)
}

async fn integration(
    State(service): State<Arc<Service>>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    respond(run(service, move |s| s.integration(&name)).await)
}

async fn set_integration(
    State(service): State<Arc<Service>>,
    UrlPath(name): UrlPath<String>,
    RawQuery(query): RawQuery,
    body: Bytes,
) -> Response {
    respond(
        run(service, move |s| {
            let dry_run = dry_run_of(query.as_deref())?;
            s.set_integration(&name, &patch_of(&body)?, dry_run)
        })
        .await,
    )
}

async fn remove_integration(
    State(service): State<Arc<Service>>,
    UrlPath(name): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> Response {
    if query.is_some_and(|q| !q.is_empty()) {
        return respond(Err(Failure::Invalid(
            "DELETE takes no query parameter and has no preview; nothing was removed".into(),
        )));
    }
    respond(run(service, move |s| s.remove_integration(&name)).await)
}

async fn set_defaults(
    State(service): State<Arc<Service>>,
    RawQuery(query): RawQuery,
    body: Bytes,
) -> Response {
    respond(
        run(service, move |s| {
            let dry_run = dry_run_of(query.as_deref())?;
            s.set_defaults(&patch_of(&body)?, dry_run)
        })
        .await,
    )
}

async fn domains(State(service): State<Arc<Service>>) -> Response {
    respond(run(service, |s| s.list_domains()).await)
}

async fn domain(State(service): State<Arc<Service>>, UrlPath(name): UrlPath<String>) -> Response {
    respond(run(service, move |s| s.domain(&name)).await)
}

async fn add_domain(
    State(service): State<Arc<Service>>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    respond(run(service, move |s| s.add_domain(&name, http::now_ms())).await)
}

async fn check_domain(
    State(service): State<Arc<Service>>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    respond(run(service, move |s| s.check_domain(&name, http::now_ms())).await)
}

async fn remove_domain(
    State(service): State<Arc<Service>>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    respond(run(service, move |s| s.remove_domain(&name)).await)
}

#[derive(serde::Deserialize)]
struct EmbedQuery {
    domain: Option<String>,
}

async fn embed(
    State(service): State<Arc<Service>>,
    UrlPath(name): UrlPath<String>,
    Query(query): Query<EmbedQuery>,
) -> Response {
    respond(
        run(service, move |s| {
            s.embed_code(&name, query.domain.as_deref())
        })
        .await,
    )
}

async fn statistics(
    State(service): State<Arc<Service>>,
    Query(query): Query<StatisticsQuery>,
) -> Response {
    respond(run(service, move |s| s.statistics(&query, http::now_ms())).await)
}
