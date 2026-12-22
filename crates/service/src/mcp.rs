//! The management operations as MCP tools: Streamable HTTP with one JSON answer per request,
//! without sessions.

use std::sync::{Arc, LazyLock};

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
active (\"on\"|\"off\"), done_message (\"on\"|\"off\"; off hides the \
\"check complete\" line of the widget, screen readers still hear it), min_age {mode \"on\"|\"off\", seconds 0.5-5}, pow {bits 10-22}, rate \
{mode, window_s, raise_at, slow_at}, automation {mode \"off\"|\"count\"|\"raise\", \
extra_bits 1-6} (only a hint the visitor's browser gives about itself, easy to evade), ip_lists \
{tor, spamhaus_drop, datacenter: like automation; \"raise\" adds 4 bits instead once the whole \
list sends rate.slow_at challenges per window}, exempt_ips (list \
of addresses or networks). null removes a value, so that the inherited one applies.";

/// One MCP tool: what is listed and what runs are the same entry.
struct Tool {
    name: &'static str,
    description: &'static str,
    properties: Value,
    required: &'static [&'static str],
    run: fn(&Service, &Actor, Value) -> Result<Value, Failure>,
}

impl Tool {
    fn schema(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": {"type": "object", "properties": self.properties,
                            "required": self.required, "additionalProperties": false},
        })
    }
}

/// Every tool, built once. A name that is not here is an error, not a default.
static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    let name = json!({"type": "string", "description": "Name of the integration."});
    let settings = json!({"type": "object", "description": SETTINGS});
    let domain = json!({"type": "string", "description": "Domain without https:// and port, for example check.customer.example."});
    let dry_run = json!({"type": "boolean", "description": "Only show the result, keep nothing."});
    vec![
        Tool {
            name: "list_integrations",
            description: "All integrations with every value that applies and where it comes \
                          from, the defaults and the IP lists.",
            properties: json!({}),
            required: &[],
            run: |service, _, given| {
                let Nothing {} = arguments(given)?;
                service.overview(http::now_ms())
            },
        },
        Tool {
            name: "get_integration",
            description: "One integration with every value that applies and where it comes from.",
            properties: json!({"name": name}),
            required: &["name"],
            run: |service, _, given| service.integration(&arguments::<Named>(given)?.name),
        },
        Tool {
            name: "set_integration",
            description: "Creates an integration or changes it, at once for new visitors. A new \
                          one needs hosts and secret_file.",
            properties: json!({"name": name, "settings": settings, "dry_run": dry_run}),
            required: &["name", "settings"],
            run: |service, actor, given| {
                let a: SetIntegration = arguments(given)?;
                service.set_integration(&a.name, &a.settings, a.dry_run, &actor.author("mcp"))
            },
        },
        Tool {
            name: "remove_integration",
            description: "Removes an integration; its forms are unknown from then on.",
            properties: json!({"name": name}),
            required: &["name"],
            run: |service, actor, given| {
                service.remove_integration(&arguments::<Named>(given)?.name, &actor.author("mcp"))
            },
        },
        Tool {
            name: "set_defaults",
            description: "Changes the values of every integration that says nothing else.",
            properties: json!({"settings": settings, "dry_run": dry_run}),
            required: &["settings"],
            run: |service, actor, given| {
                let a: SetDefaults = arguments(given)?;
                service.set_defaults(&a.settings, a.dry_run, &actor.author("mcp"))
            },
        },
        Tool {
            name: "list_domains",
            description: "The entered external domains with their state in plain words and the DNS \
                          records each one needs.",
            properties: json!({}),
            required: &[],
            run: |service, _, given| {
                let Nothing {} = arguments(given)?;
                service.list_domains()
            },
        },
        Tool {
            name: "add_domain",
            description: "Enters an external domain (for example check.customer.example) and \
                          names the DNS records it needs. It is served only after check_domain \
                          passed. From the first entry on, browsers are served only under \
                          active domains and the server's own name: enter the old addresses too.",
            properties: json!({"name": domain}),
            required: &["name"],
            run: |service, _, given| {
                service.add_domain(&arguments::<Named>(given)?.name, http::now_ms())
            },
        },
        Tool {
            name: "check_domain",
            description: "Checks the DNS of an entered domain now (CNAME chain, A, AAAA; a \
                          different IPv6 is an error). The domain is active only if it passes.",
            properties: json!({"name": domain}),
            required: &["name"],
            run: |service, _, given| {
                service.check_domain(&arguments::<Named>(given)?.name, http::now_ms())
            },
        },
        Tool {
            name: "remove_domain",
            description: "Removes an external domain; it is not served from then on.",
            properties: json!({"name": domain}),
            required: &["name"],
            run: |service, _, given| service.remove_domain(&arguments::<Named>(given)?.name),
        },
        Tool {
            name: "get_embed_code",
            description: "The HTML for a form of an integration, with the address of an active \
                          domain. Without domain, the only active one is taken.",
            properties: json!({"integration": name, "domain": domain}),
            required: &["integration"],
            run: |service, _, given| {
                let a: Embed = arguments(given)?;
                service.embed_code(&a.integration, a.domain.as_deref())
            },
        },
        Tool {
            name: "get_statistics",
            description: "Sums and history per integration: challenges, solutions, accepted and \
                          rejected tokens, raised difficulty.",
            properties: json!({
                "integration": name,
                "from": {"type": "integer", "description": "Milliseconds since 1970."},
                "to": {"type": "integer", "description": "Milliseconds since 1970."},
                "resolution": {"type": "string", "enum": ["hour", "day"]},
            }),
            required: &[],
            run: |service, _, given| {
                service.statistics(&arguments::<StatisticsQuery>(given)?, http::now_ms())
            },
        },
        Tool {
            name: "get_defaults",
            description: "The values every integration gets that says nothing else, and each \
                          integration with the value that applies to it and where it comes from.",
            properties: json!({}),
            required: &[],
            run: |service, _, given| {
                let Nothing {} = arguments(given)?;
                service.defaults()
            },
        },
        Tool {
            name: "get_ip_lists",
            description: "The IP lists that are loaded: state, age in hours and number of \
                          entries. They only make the task harder, they never block.",
            properties: json!({}),
            required: &[],
            run: |service, _, given| {
                let Nothing {} = arguments(given)?;
                service.ip_lists(http::now_ms())
            },
        },
        Tool {
            name: "refresh_ip_lists",
            description: "Fetches every loaded IP list now instead of when it is due; the \
                          result shows in get_ip_lists after a few seconds.",
            properties: json!({}),
            required: &[],
            run: |service, _, given| {
                let Nothing {} = arguments(given)?;
                service
                    .request_refresh()
                    .map(|lists| json!({"requested": lists}))
            },
        },
        Tool {
            name: "list_changes",
            description: "What was changed in the settings, newest first: who, when, by which way and field by field from what to what (null: inherited).",
            properties: json!({"integration": name, "limit": {"type": "integer", "description": "1 to 500, default 50."}}),
            required: &[],
            run: |service, _, given| service.changes(&arguments::<ChangesQuery>(given)?),
        },
    ]
});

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
struct Embed {
    integration: String,
    domain: Option<String>,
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
        "tools/list" => result(
            id,
            json!({"tools": TOOLS.iter().map(Tool::schema).collect::<Vec<_>>()}),
        ),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
                return error(id, -32602, "there is no such tool");
            };
            let run = tool.run;
            let given = match params.get_mut("arguments").map(Value::take) {
                None | Some(Value::Null) => json!({}),
                Some(given) => given,
            };
            let answer = admin::run(service, move |s| run(s, &actor, given)).await;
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
