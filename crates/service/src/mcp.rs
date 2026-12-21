//! The management operations as MCP tools: Streamable HTTP with one JSON answer per request,
//! without sessions.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::admin::Actor;
use crate::manage::{ChangesQuery, Failure, StatisticsQuery};
use crate::{Service, admin, http};

/// Protocol versions that work with this server; the first one is offered to a newer client.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const SETTINGS: &str = "Only the fields to change (JSON merge patch): hosts (list of host \
names), secret_file (path of the file with the secret of the operator's server), sitekey, \
active (\"on\"|\"off\"), min_age {mode \"on\"|\"off\", seconds 0.5-5}, pow {bits 10-22}, rate \
{mode, window_s, raise_at, reject_at}, automation {mode \"off\"|\"count\"|\"raise\", \
extra_bits 1-6}, ip_lists {tor, spamhaus_drop, datacenter: like automation}, exempt_ips (list \
of addresses or networks). null removes a value, so that the inherited one applies.";

fn tools() -> Value {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": {"type": "object", "properties": properties,
                            "required": required, "additionalProperties": false},
        })
    };
    let name = json!({"type": "string", "description": "Name of the integration."});
    let settings = json!({"type": "object", "description": SETTINGS});
    let dry_run = json!({"type": "boolean", "description": "Only show the result, keep nothing."});
    json!([
        tool(
            "list_integrations",
            "All integrations with every value that applies and where it comes from, the \
             defaults and the IP lists.",
            json!({}),
            &[],
        ),
        tool(
            "get_integration",
            "One integration with every value that applies and where it comes from.",
            json!({"name": name}),
            &["name"],
        ),
        tool(
            "set_integration",
            "Creates an integration or changes it, at once for new visitors. A new one needs \
             hosts and secret_file.",
            json!({"name": name, "settings": settings, "dry_run": dry_run}),
            &["name", "settings"],
        ),
        tool(
            "remove_integration",
            "Removes an integration; its forms are unknown from then on.",
            json!({"name": name}),
            &["name"],
        ),
        tool(
            "set_defaults",
            "Changes the values of every integration that says nothing else.",
            json!({"settings": settings, "dry_run": dry_run}),
            &["settings"],
        ),
        tool(
            "get_statistics",
            "Sums and history per integration: challenges, solutions, accepted and rejected \
             tokens, raised difficulty.",
            json!({
                "integration": name,
                "from": {"type": "integer", "description": "Milliseconds since 1970."},
                "to": {"type": "integer", "description": "Milliseconds since 1970."},
                "resolution": {"type": "string", "enum": ["hour", "day"]},
            }),
            &[],
        ),
        tool(
            "list_changes",
            "What was changed in the settings, newest first: who, when, by which way and \
             field by field from what to what (null: inherited).",
            json!({
                "integration": name,
                "limit": {"type": "integer", "description": "1 to 500, default 50."},
            }),
            &[],
        ),
        tool(
            "create_setup_link",
            "A link for setting up one more passkey for the management page. Valid for 15 \
             minutes, works once.",
            json!({}),
            &[],
        ),
        tool(
            "list_passkeys",
            "The passkeys that may sign in to the management page, with name, creation and \
             last use.",
            json!({}),
            &[],
        ),
        tool(
            "remove_passkey",
            "Takes a passkey away; its sessions end with it.",
            json!({"id": {"type": "string", "description": "Id from list_passkeys."}}),
            &["id"],
        ),
    ])
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasskeyId {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetIntegration {
    name: String,
    settings: Value,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetDefaults {
    settings: Value,
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

fn arguments<T: for<'de> Deserialize<'de>>(given: Value) -> Result<T, Failure> {
    serde_json::from_value(given).map_err(|e| Failure::Invalid(format!("arguments: {e}")))
}

fn call(service: &Service, actor: &Actor, tool: &str, given: Value) -> Result<Value, Failure> {
    match tool {
        "list_integrations" => {
            let Nothing {} = arguments(given)?;
            service.overview(http::now_ms())
        }
        "get_integration" => service.integration(&arguments::<Named>(given)?.name),
        "set_integration" => {
            let a: SetIntegration = arguments(given)?;
            service.set_integration(&a.name, &a.settings, a.dry_run, &actor.author("mcp"))
        }
        "remove_integration" => {
            service.remove_integration(&arguments::<Named>(given)?.name, &actor.author("mcp"))
        }
        "set_defaults" => {
            let a: SetDefaults = arguments(given)?;
            service.set_defaults(&a.settings, a.dry_run, &actor.author("mcp"))
        }
        "create_setup_link" => {
            let Nothing {} = arguments(given)?;
            service.create_setup_link(http::now_ms())
        }
        "list_passkeys" => {
            let Nothing {} = arguments(given)?;
            service.passkeys()
        }
        "remove_passkey" => service.remove_passkey(&arguments::<PasskeyId>(given)?.id),
        "list_changes" => service.changes(&arguments::<ChangesQuery>(given)?),
        _ => service.statistics(&arguments::<StatisticsQuery>(given)?, http::now_ms()),
    }
}

fn error(id: Value, code: i32, message: &str) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
        .into_response()
}

fn result(id: Value, result: Value) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

pub(crate) async fn handle(
    State(service): State<Arc<Service>>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // agents send no Origin; a web page must not reach this, also not by DNS rebinding
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(mut message) = serde_json::from_slice::<Value>(&body) else {
        return error(Value::Null, -32700, "not JSON");
    };
    let id = message.get("id").cloned();
    let Some(method) = message["method"].as_str().map(String::from) else {
        return error(id.unwrap_or(Value::Null), -32600, "not a request");
    };
    let Some(id) = id else {
        return StatusCode::ACCEPTED.into_response();
    };
    let mut params = message
        .get_mut("params")
        .map(Value::take)
        .unwrap_or(Value::Null);
    match method.as_str() {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&VERSIONS[0]);
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "torwache", "version": env!("CARGO_PKG_VERSION")},
                }),
            )
        }
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({"tools": tools()})),
        "tools/call" => {
            let tool = params["name"].as_str().unwrap_or_default().to_string();
            let known = tools();
            let known = known.as_array().expect("a list");
            if !known.iter().any(|t| t["name"] == tool.as_str()) {
                return error(id, -32602, "there is no such tool");
            }
            let given = match params.get_mut("arguments").map(Value::take) {
                None | Some(Value::Null) => json!({}),
                Some(given) => given,
            };
            let answer = admin::run(service, move |s| call(s, &actor, &tool, given)).await;
            let content = |text: String| json!([{"type": "text", "text": text}]);
            result(
                id,
                match answer {
                    Ok(value) => {
                        json!({"content": content(value.to_string()), "structuredContent": value})
                    }
                    Err(failure) => {
                        json!({"content": content(failure.message().into()), "isError": true})
                    }
                },
            )
        }
        _ => error(id, -32601, "unknown method"),
    }
}
