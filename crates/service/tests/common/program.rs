//! The real program with real HTTP, as an operator runs it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;

pub const DEADLINE: Duration = Duration::from_secs(20);
pub const ADMIN_TOKEN: &str = "admin-token-for-tests-0123456789abcdef";

pub const LISTS_OFF: [(&str, &str); 3] = [
    ("TORWACHE_LIST_TOR", "off"),
    ("TORWACHE_LIST_SPAMHAUS_DROP", "off"),
    ("TORWACHE_LIST_DATACENTER", "off"),
];

pub struct Program {
    pub child: Child,
    pub api: SocketAddr,
    /// `None` without an admin token.
    pub management: Option<SocketAddr>,
    log: Receiver<String>,
    pub seen: Vec<String>,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The program as configured by the environment of the folder `e`.
pub fn command(e: &Env) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_torwache"));
    command
        .env("TORWACHE_ADDRESS", "127.0.0.1:0")
        .env("TORWACHE_ADMIN_ADDRESS", "127.0.0.1:0")
        .env("TORWACHE_ADMIN_TOKEN_FILE", e.path("admin_token"))
        .env("TORWACHE_CONFIG", e.path("torwache.toml"))
        .env("TORWACHE_KEY_FILE", e.path("key"))
        .env("TORWACHE_DB_FILE", e.path("torwache.db"))
        .envs(LISTS_OFF)
        .env("TORWACHE_LIST_DIR", e.path("lists"));
    command
}

impl Program {
    pub fn start(e: &Env, proxies: &str) -> Self {
        Self::start_with(e, proxies, &[])
    }

    /// The IP lists are off unless `env` names a source: tests never reach the internet.
    pub fn start_with(e: &Env, proxies: &str, env: &[(&str, &str)]) -> Self {
        let mut child = command(e)
            .env("TORWACHE_PROXIES", proxies)
            .envs(env.iter().copied())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (sender, log) = channel();
        let stderr = BufReader::new(child.stderr.take().unwrap());
        std::thread::spawn(move || {
            for line in stderr.lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });
        let mut p = Self {
            child,
            api: SocketAddr::from(([127, 0, 0, 1], 0)),
            management: None,
            log,
            seen: Vec::new(),
        };
        let line = p.wait_for("listening on ");
        let (_, rest) = line.split_once("listening on ").unwrap();
        let (api, management) = rest.split_once(", ").unwrap_or((rest, ""));
        p.api = api.parse().unwrap();
        p.management = management
            .strip_prefix("management on ")
            .map(|a| a.parse().unwrap());
        p
    }

    pub fn wait_for_exit(&mut self) {
        self.child.wait().unwrap();
    }

    /// A line that is in the log already, or that comes.
    pub fn log_line(&mut self, part: &str) -> String {
        match self.seen.iter().find(|line| line.contains(part)) {
            Some(line) => line.clone(),
            None => self.wait_for(part),
        }
    }

    pub fn wait_for(&mut self, part: &str) -> String {
        let end = Instant::now() + DEADLINE;
        while let Ok(line) = self.log.recv_timeout(end - Instant::now()) {
            self.seen.push(line.clone());
            if line.contains(part) {
                return line;
            }
        }
        panic!("\"{part}\" did not appear. Log:\n{}", self.seen.join("\n"));
    }

    /// Stops the program and returns the whole log, including what was read before.
    pub fn finish(&mut self) -> Vec<String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // the reader ends at the end of the pipe, and with it the channel
        while let Ok(line) = self.log.recv() {
            self.seen.push(line);
        }
        std::mem::take(&mut self.seen)
    }

    /// Update with `stop-first`: SIGTERM stops cleanly.
    pub fn stop(mut self) {
        let status = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        assert!(self.child.wait().unwrap().success());
        assert!(TcpStream::connect(self.api).is_err());
    }

    pub fn ask(&self, sitekey: &str, origin: &str, headers: &[(&str, &str)]) -> Reply {
        let mut all = vec![("Origin", origin)];
        all.extend_from_slice(headers);
        let body = json!({"sitekey": sitekey, "action": "contact"});
        send(self.api, "POST", "/v1/challenge", &all, &body.to_string())
    }

    /// The challenge of the contact form, optionally through a proxy.
    pub fn challenge(&self, from: Option<&str>) -> Reply {
        let headers: Vec<_> = from.map(|f| ("X-Forwarded-For", f)).into_iter().collect();
        self.ask("sk_contact_0001", ORIGIN_CONTACT, &headers)
    }

    /// Like the widget: fetch a challenge, compute, wait for the minimum age, fetch the token.
    pub fn token_of(&self, sitekey: &str, origin: &str) -> String {
        let a = self.ask(sitekey, origin, &[]);
        assert_eq!(a.status, 200, "{}", a.text);
        let challenge = a.json()["challenge"].as_str().unwrap().to_string();
        let nonce = compute(&challenge, a.json()["bits"].as_u64().unwrap() as u8);
        std::thread::sleep(Duration::from_millis(550));
        let body = json!({"challenge": challenge, "nonce": nonce}).to_string();
        let a = send(self.api, "POST", "/v1/solve", &[("Origin", origin)], &body);
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()["token"].as_str().unwrap().to_string()
    }

    pub fn token(&self) -> String {
        self.token_of("sk_contact_0001", ORIGIN_CONTACT)
    }

    /// Like the operator's server.
    pub fn verify_with(&self, secret: &str, token: &str) -> Reply {
        let body = json!({"secret": secret, "token": token, "action": "contact"});
        send(self.api, "POST", "/v1/verify", &[], &body.to_string())
    }

    pub fn verify(&self, token: &str) -> Reply {
        self.verify_with(SECRET_CONTACT, token)
    }

    /// Like a person's tool or the PWA: the management API with the admin token.
    pub fn admin(&self, method: &str, path: &str, body: Value) -> Reply {
        let bearer = format!("Bearer {ADMIN_TOKEN}");
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        send(
            self.management.expect("management is on"),
            method,
            path,
            &[("Authorization", &bearer)],
            &body,
        )
    }

    /// The sums per name for one integration, over the last day.
    pub fn totals(&self, integration: &str) -> Value {
        let a = self.admin(
            "GET",
            &format!("/admin/v1/stats?integration={integration}"),
            Value::Null,
        );
        assert_eq!(a.status, 200, "{}", a.text);
        a.json()["integrations"][integration]["totals"].clone()
    }
}

pub struct Reply {
    pub status: u16,
    pub headers: String,
    pub text: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("not JSON: {}", self.text))
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.lines().find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| v.trim())
        })
    }
}

pub fn send(
    to: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Reply {
    let mut s = TcpStream::connect(to).unwrap();
    s.set_read_timeout(Some(DEADLINE)).unwrap();
    // a test may name the host a visitor asked for, as a reverse proxy passes it on
    let host = if headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("host")) {
        String::new()
    } else {
        format!("Host: {to}\r\n")
    };
    let mut text = format!(
        "{method} {path} HTTP/1.1\r\n{host}Connection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(body);
    s.write_all(text.as_bytes()).unwrap();
    let mut raw = String::new();
    s.read_to_string(&mut raw).unwrap();
    let (head, text) = raw.split_once("\r\n\r\n").unwrap();
    Reply {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        headers: head.to_string(),
        text: text.to_string(),
    }
}

/// One MCP message as an agent sends it.
pub fn mcp(p: &Program, message: Value) -> Reply {
    let bearer = format!("Bearer {ADMIN_TOKEN}");
    send(
        p.management.unwrap(),
        "POST",
        "/mcp",
        &[
            ("Authorization", &bearer),
            ("Accept", "application/json, text/event-stream"),
        ],
        &message.to_string(),
    )
}

/// The result of a tool call: its data, or the error text.
pub fn call(p: &Program, tool: &str, arguments: Value) -> Result<Value, String> {
    let a = mcp(
        p,
        json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
               "params": {"name": tool, "arguments": arguments}}),
    );
    assert_eq!(a.status, 200, "{}", a.text);
    let answer = a.json();
    assert_eq!(answer["id"], 7);
    let result = &answer["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_string();
    if result["isError"] == true {
        return Err(text);
    }
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        result["structuredContent"]
    );
    Ok(result["structuredContent"].clone())
}
