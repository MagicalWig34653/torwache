//! The management API and MCP, on an address of their own and only with the admin token.

use std::path::Path;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{
    DefaultBodyLimit, Extension, Path as UrlPath, Query, RawQuery, Request, State,
};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state, map_response};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::auth::Opened;
use crate::db::Author;
use crate::db::access::{CodeFor, SESSION_MAX_MS};
use crate::manage::{ChangesQuery, Failure, RejectionQuery, StatisticsQuery};
use crate::{Service, http, mcp, system_error, web};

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

/// What the gate in front of the management needs.
#[derive(Clone)]
struct Gate {
    service: Arc<Service>,
    /// `None`: no admin token file, only persons and assistant keys.
    token: Option<TokenDigest>,
}

pub fn router(service: Arc<Service>, token: Option<TokenDigest>) -> Router {
    let gate = Gate {
        service: service.clone(),
        token,
    };
    // only for the admin token or a session; MCP only for the token or an assistant key
    let guarded = Router::new()
        .route("/admin/v1/integrations", get(overview))
        .route(
            "/admin/v1/integrations/{name}",
            get(integration)
                .patch(set_integration)
                .delete(remove_integration),
        )
        .route("/admin/v1/integrations/{name}/secret", post(rotate_secret))
        .route("/admin/v1/defaults", get(defaults).patch(set_defaults))
        .route("/admin/v1/ip-lists", get(ip_lists))
        .route("/admin/v1/ip-lists/refresh", post(refresh_ip_lists))
        .route("/admin/v1/integrations/{name}/embed", get(embed))
        .route("/admin/v1/domains", get(domains))
        .route(
            "/admin/v1/domains/{name}",
            get(domain).put(add_domain).delete(remove_domain),
        )
        .route("/admin/v1/domains/{name}/check", post(check_domain))
        .route("/admin/v1/stats", get(statistics))
        .route("/admin/v1/rejections", get(rejections))
        .route("/admin/v1/changes", get(changes))
        .route("/admin/v1/setup-links", post(setup_link))
        .route("/admin/v1/access/changes", get(access_changes))
        .route("/admin/v1/people", get(people))
        .route("/admin/v1/people/{id}", delete(remove_person))
        .route("/admin/v1/passkeys/{id}", delete(remove_passkey))
        .route("/admin/v1/password", put(set_password))
        .route("/admin/v1/settings/password-login", put(set_password_login))
        .route("/admin/v1/agent-keys", get(agent_keys).post(add_agent_key))
        .route("/admin/v1/agent-keys/{id}", delete(remove_agent_key))
        .route("/admin/v1/auth/session", get(whoami))
        .route("/admin/v1/auth/logout", post(logout))
        .route("/mcp", post(mcp::handle))
        .layer(from_fn_with_state(gate, authorize));
    // the steps of signing in, before there is a session, and the page itself
    let open = Router::new()
        .route("/admin/v1/auth/info", get(sign_in_info))
        .route("/admin/v1/auth/register/options", post(register_options))
        .route("/admin/v1/auth/register", post(register))
        .route("/admin/v1/auth/login/options", post(login_options))
        .route("/admin/v1/auth/login", post(login))
        .route("/admin/v1/auth/password-login", post(password_login));
    guarded
        .merge(open)
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .layer(map_response(http::no_store))
        .fallback(web::serve)
        .with_state(service)
}

const COOKIE: &str = "torwache_session";

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer")],
        Json(json!({"error": "not signed in: the admin token or a session is missing or wrong"})),
    )
        .into_response()
}

/// The session token of the `Cookie` header.
fn session_token(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    cookies.split(';').find_map(|part| {
        let (name, value) = part.trim().split_once('=')?;
        (name == COOKIE).then(|| value.to_string())
    })
}

/// Who is let in: the holder of the admin token, a signed-in person (not for MCP) or an AI
/// assistant with its key (only MCP). Digests are compared, so that the time of the comparison
/// says nothing about the token.
async fn authorize(State(gate): State<Gate>, mut request: Request, next: Next) -> Response {
    let headers = request.headers();
    let mcp = request.uri().path() == "/mcp";
    let actor = if let Some(value) = headers.get(header::AUTHORIZATION) {
        let bearer = value
            .to_str()
            .ok()
            .and_then(|value| value.strip_prefix("Bearer "));
        let given = bearer.map(|token| TokenDigest::from(Sha256::digest(token.as_bytes())));
        if given.is_some() && given == gate.token {
            Some(Actor::new("admin token", "token", true))
        } else if let Some(key) = bearer.filter(|_| mcp) {
            let service = gate.service.clone();
            let key = key.to_string();
            tokio::task::spawn_blocking(move || service.agent(&key, http::now_ms()))
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
                .map(|key| Actor::new(&key.name, "agent", key.may_write))
        } else {
            None
        }
    } else if !mcp && let Some(token) = session_token(headers) {
        let service = gate.service.clone();
        let asked = token.clone();
        let owner = tokio::task::spawn_blocking(move || service.session(&asked, http::now_ms()))
            .await
            .ok()
            .and_then(Result::ok)
            .flatten();
        if owner.is_some() && !request.method().is_safe() {
            // the cookie goes along with a form on any other site: only the own page may write
            let page = gate.service.admin_origin().map(|o| o.origin.as_str());
            let from = request
                .headers()
                .get(header::ORIGIN)
                .and_then(|o| o.to_str().ok());
            if page.is_none() || from != page {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({"error": "changes are only accepted from the management page"})),
                )
                    .into_response();
            }
        }
        owner.map(|owner| Actor {
            person: Some(owner.person_id),
            session: Some(token),
            ..Actor::new(&owner.name, "session", true)
        })
    } else {
        None
    };
    let Some(actor) = actor else {
        return unauthorized();
    };
    request.extensions_mut().insert(actor);
    next.run(request).await
}

/// Who a request comes from, once it is let in.
#[derive(Clone)]
pub(crate) struct Actor {
    pub name: String,
    /// `token`, `session` or `agent`.
    kind: &'static str,
    /// Only an assistant key can be limited to reading.
    pub may_write: bool,
    person: Option<String>,
    session: Option<String>,
}

impl Actor {
    fn new(name: &str, kind: &'static str, may_write: bool) -> Self {
        Self {
            name: name.into(),
            kind,
            may_write,
            person: None,
            session: None,
        }
    }

    /// Access is for people who are signed in. The admin token is what assistants and scripts
    /// hold, so it neither reads nor changes who may sign in (decision 4 of the concept).
    fn person(&self) -> Result<&str, Response> {
        if let Some(id) = &self.person {
            return Ok(id);
        }
        Err((
            StatusCode::FORBIDDEN,
            Json(
                json!({"error": "access is managed by a person who is signed in on the \
                                  management page, not with the admin token"}),
            ),
        )
            .into_response())
    }

    pub(crate) fn author(&self, via: &'static str) -> Author {
        Author {
            actor: self.name.clone(),
            via,
        }
    }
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
                Failure::Denied(_) => StatusCode::UNAUTHORIZED,
                Failure::Invalid(_) => StatusCode::BAD_REQUEST,
                Failure::DomainRequired { .. } => StatusCode::BAD_REQUEST,
                Failure::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
                Failure::TooMany(_) => StatusCode::TOO_MANY_REQUESTS,
            };
            let mut body = json!({"error": failure.message()});
            if let Failure::DomainRequired { domains, .. } = failure {
                body["domains"] = json!(domains);
            }
            (status, Json(body)).into_response()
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
    Extension(actor): Extension<Actor>,
    UrlPath(name): UrlPath<String>,
    RawQuery(query): RawQuery,
    body: Bytes,
) -> Response {
    respond(
        run(service, move |s| {
            let dry_run = dry_run_of(query.as_deref())?;
            s.set_integration(&name, &patch_of(&body)?, dry_run, &actor.author("api"))
        })
        .await,
    )
}

async fn remove_integration(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    UrlPath(name): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> Response {
    if query.is_some_and(|q| !q.is_empty()) {
        return respond(Err(Failure::Invalid(
            "DELETE takes no query parameter and has no preview; nothing was removed".into(),
        )));
    }
    respond(
        run(service, move |s| {
            s.remove_integration(&name, &actor.author("api"))
        })
        .await,
    )
}

async fn set_defaults(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    RawQuery(query): RawQuery,
    body: Bytes,
) -> Response {
    respond(
        run(service, move |s| {
            let dry_run = dry_run_of(query.as_deref())?;
            s.set_defaults(&patch_of(&body)?, dry_run, &actor.author("api"))
        })
        .await,
    )
}

async fn defaults(State(service): State<Arc<Service>>) -> Response {
    respond(run(service, |s| s.defaults()).await)
}

async fn ip_lists(State(service): State<Arc<Service>>) -> Response {
    respond(run(service, |s| s.ip_lists(http::now_ms())).await)
}

async fn refresh_ip_lists(State(service): State<Arc<Service>>) -> Response {
    respond(
        run(service, |s| {
            s.request_refresh().map(|lists| json!({"requested": lists}))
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

async fn rejections(
    State(service): State<Arc<Service>>,
    Query(query): Query<RejectionQuery>,
) -> Response {
    respond(run(service, move |s| s.rejections(&query, http::now_ms())).await)
}

async fn changes(
    State(service): State<Arc<Service>>,
    Query(query): Query<ChangesQuery>,
) -> Response {
    respond(run(service, move |s| s.changes(&query)).await)
}

async fn rotate_secret(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    respond(
        run(service, move |s| {
            s.rotate_secret(&name, &actor.author("api"))
        })
        .await,
    )
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SetupLink {
    /// Invites a new person of this name; without it, one more passkey for the caller.
    name: Option<String>,
}

/// Only a person who is signed in makes links, so only a person decides who joins them.
async fn setup_link(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    body: Bytes,
) -> Response {
    let me = match actor.person() {
        Ok(me) => me.to_string(),
        Err(no) => return no,
    };
    respond(
        run(service, move |s| {
            let a: SetupLink = if body.is_empty() || &body[..] == b"null" {
                SetupLink::default()
            } else {
                body_of(&body)?
            };
            let for_whom = CodeFor {
                person_id: a.name.is_none().then_some(me),
                name: a.name,
            };
            s.create_setup_link(for_whom, http::now_ms(), &actor.author("api"))
        })
        .await,
    )
}

async fn access_changes(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    if let Err(no) = actor.person() {
        return no;
    }
    respond(run(service, |s| s.access_changes(100)).await)
}

async fn people(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    let me = match actor.person() {
        Ok(me) => me.to_string(),
        Err(no) => return no,
    };
    respond(run(service, move |s| s.people(&me)).await)
}

async fn remove_person(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if let Err(no) = actor.person() {
        return no;
    }
    let author = actor.author("api");
    respond(
        run(service, move |s| {
            s.remove_person(&id, &author, http::now_ms())
        })
        .await,
    )
}

async fn remove_passkey(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if let Err(no) = actor.person() {
        return no;
    }
    let author = actor.author("api");
    respond(
        run(service, move |s| {
            s.remove_passkey(&id, &author, http::now_ms())
        })
        .await,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetPassword {
    password: String,
}

async fn set_password(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    body: Bytes,
) -> Response {
    let me = match actor.person() {
        Ok(me) => me.to_string(),
        Err(no) => return no,
    };
    let author = actor.author("api");
    respond(
        run(service, move |s| {
            let a: SetPassword = body_of(&body)?;
            s.set_password(&me, &a.password, http::now_ms(), &author)
        })
        .await,
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Switch {
    on: bool,
}

async fn set_password_login(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    body: Bytes,
) -> Response {
    if let Err(no) = actor.person() {
        return no;
    }
    let author = actor.author("api");
    respond(
        run(service, move |s| {
            let a: Switch = body_of(&body)?;
            s.set_password_login(a.on, http::now_ms(), &author)
        })
        .await,
    )
}

async fn agent_keys(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    if let Err(no) = actor.person() {
        return no;
    }
    respond(run(service, |s| s.agent_keys()).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewAgentKey {
    name: String,
    write: bool,
}

async fn add_agent_key(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    body: Bytes,
) -> Response {
    if let Err(no) = actor.person() {
        return no;
    }
    let author = actor.author("api");
    respond(
        run(service, move |s| {
            let a: NewAgentKey = body_of(&body)?;
            s.create_agent_key(&a.name, a.write, http::now_ms(), &author)
        })
        .await,
    )
}

async fn remove_agent_key(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if let Err(no) = actor.person() {
        return no;
    }
    let author = actor.author("api");
    respond(
        run(service, move |s| {
            s.remove_agent_key(&id, &author, http::now_ms())
        })
        .await,
    )
}

async fn whoami(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    let public_url = service.public_url().map(String::from);
    let person = actor.person.clone();
    respond(
        run(service, move |s| {
            let has_password = match &person {
                Some(id) => s.has_password(id)?,
                None => false,
            };
            Ok(json!({
                "kind": actor.kind,
                "actor": actor.name,
                "person_id": person,
                "has_password": has_password,
                "public_url": public_url,
                "password_login": s.sign_in_info()?["password_login"],
            }))
        })
        .await,
    )
}

async fn sign_in_info(State(service): State<Arc<Service>>) -> Response {
    if let Err(off) = passkeys_on(&service) {
        return off;
    }
    respond(run(service, |s| s.sign_in_info()).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordLogin {
    name: String,
    password: String,
}

async fn password_login(State(service): State<Arc<Service>>, body: Bytes) -> Response {
    if let Err(off) = passkeys_on(&service) {
        return off;
    }
    let worker = service.clone();
    let result = tokio::task::spawn_blocking(move || {
        let a: PasswordLogin = body_of(&body)?;
        worker.password_login(&a.name, &a.password, http::now_ms())
    })
    .await
    .unwrap_or_else(|_| Err(Failure::Storage("the operation broke off".into())));
    opened(service, result).await
}

fn cookie_header(service: &Service, value: &str, max_age_s: u64) -> String {
    let secure = service.admin_origin().is_some_and(|o| o.secure());
    format!(
        "{COOKIE}={value}; HttpOnly; SameSite=Strict; Path=/admin; Max-Age={max_age_s}{}",
        if secure { "; Secure" } else { "" }
    )
}

async fn logout(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    if let Some(token) = actor.session {
        let _ = run(service.clone(), move |s| {
            s.end_session(&token).map(|()| Value::Null)
        })
        .await;
    }
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, cookie_header(&service, "", 0))],
    )
        .into_response()
}

/// The answer to a registration or login: the session as a cookie.
async fn opened(service: Arc<Service>, result: Result<Opened, Failure>) -> Response {
    match result {
        Ok(opened) => {
            let max_age = SESSION_MAX_MS / 1000;
            let cookie = cookie_header(&service, &opened.token, max_age);
            (
                [(header::SET_COOKIE, cookie)],
                Json(json!({"label": opened.label, "expires": opened.expires_ms})),
            )
                .into_response()
        }
        Err(failure) => respond(Err(failure)),
    }
}

/// Without `TORWACHE_ADMIN_ORIGIN` the steps of signing in do not exist.
fn passkeys_on(service: &Service) -> Result<(), Response> {
    match service.admin_origin() {
        Some(_) => Ok(()),
        None => Err(StatusCode::NOT_FOUND.into_response()),
    }
}

fn body_of<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(body).map_err(|e| Failure::Invalid(format!("the request: {e}")))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegisterOptions {
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Register {
    code: String,
    label: Option<String>,
    credential: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    login_id: String,
    credential: Value,
}

async fn register_options(State(service): State<Arc<Service>>, body: Bytes) -> Response {
    if let Err(off) = passkeys_on(&service) {
        return off;
    }
    respond(
        run(service, move |s| {
            let a: RegisterOptions = body_of(&body)?;
            s.registration_options(&a.code, http::now_ms())
        })
        .await,
    )
}

async fn register(State(service): State<Arc<Service>>, body: Bytes) -> Response {
    if let Err(off) = passkeys_on(&service) {
        return off;
    }
    let worker = service.clone();
    let result = tokio::task::spawn_blocking(move || {
        let a: Register = body_of(&body)?;
        worker.register(
            &a.code,
            a.label.as_deref().unwrap_or_default(),
            &a.credential,
            http::now_ms(),
        )
    })
    .await
    .unwrap_or_else(|_| Err(Failure::Storage("the operation broke off".into())));
    opened(service, result).await
}

async fn login_options(State(service): State<Arc<Service>>) -> Response {
    if let Err(off) = passkeys_on(&service) {
        return off;
    }
    respond(run(service, |s| s.login_options(http::now_ms())).await)
}

async fn login(State(service): State<Arc<Service>>, body: Bytes) -> Response {
    if let Err(off) = passkeys_on(&service) {
        return off;
    }
    let worker = service.clone();
    let result = tokio::task::spawn_blocking(move || {
        let a: Login = body_of(&body)?;
        worker.login(&a.login_id, &a.credential, http::now_ms())
    })
    .await
    .unwrap_or_else(|_| Err(Failure::Storage("the operation broke off".into())));
    opened(service, result).await
}
