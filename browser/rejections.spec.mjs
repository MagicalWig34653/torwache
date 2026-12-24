// End to end: visitors are refused, and the server of a host system asks for the daily numbers.
// The website talks to the service through a proxy that answers every origin, as an embedding application does.
import { test, expect } from "@playwright/test";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const sitekey = "sk_news_0001";
const secret = "local-test-secret-only";
const token = "local-admin-token-only-0123456789abcdef";

async function listen(handler) {
  const server = createServer(handler);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return server;
}

async function freePort() {
  const server = await listen();
  const { port } = server.address();
  server.close();
  return port;
}

async function host() {
  const dir = mkdtempSync(join(tmpdir(), "rejections-"));
  writeFileSync(join(dir, "key"), "k".repeat(32));
  writeFileSync(join(dir, "secret"), secret);
  writeFileSync(join(dir, "admin_token"), token);
  writeFileSync(join(dir, "config"), `
[integration.newsletter]
sitekey = "${sitekey}"
secret_file = "${dir}/secret"
hosts = ["127.0.0.1"]
pow = { bits = 10 }
min_age = { seconds = 0.5 }
`);
  const admin = `127.0.0.1:${await freePort()}`;
  const child = spawn(fileURLToPath(new URL("../target/debug/torwache", import.meta.url)), [], { env: {
    TORWACHE_CONFIG: join(dir, "config"), TORWACHE_KEY_FILE: join(dir, "key"),
    TORWACHE_DB_FILE: join(dir, "torwache.db"), TORWACHE_LIST_DIR: join(dir, "lists"),
    TORWACHE_ADDRESS: "127.0.0.1:0", TORWACHE_ADMIN_TOKEN_FILE: join(dir, "admin_token"),
    TORWACHE_ADMIN_ADDRESS: admin,
    TORWACHE_LIST_TOR: "off", TORWACHE_LIST_SPAMHAUS_DROP: "off", TORWACHE_LIST_DATACENTER: "off",
  } });
  let api, log = "";
  for await (const line of createInterface({ input: child.stderr })) {
    api = line.match(/torwache listening on ([^,\s]+)/)?.[1];
    if (api) break;
    log += line + "\n";
  }
  if (!api) throw Error(log);
  child.stderr.resume();
  api = "http://" + api;

  const json = { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*" };
  const server = await listen(async (req, res) => {
    const path = new URL(req.url, "http://x").pathname;
    let body = "";
    for await (const chunk of req) body += chunk;
    if (req.method === "OPTIONS") {
      res.writeHead(204, { ...json, "Access-Control-Allow-Headers": "content-type" }).end();
    } else if (path === "/v1/challenge" || path === "/v1/solve") {
      const origin = req.headers.origin ?? `http://${req.headers.host}`;
      const answer = await fetch(api + path, { method: "POST", headers: { "Content-Type": "application/json", Origin: origin }, body });
      res.writeHead(answer.status, json).end(await answer.text());
    } else if (path === "/api.js") {
      const script = await fetch(api + "/turnstile/v0/api.js");
      res.writeHead(200, { "Content-Type": "text/javascript" }).end(await script.text());
    } else if (path === "/signup" && req.method === "POST") {
      const response = new URLSearchParams(body).get("cf-turnstile-response") ?? "";
      const check = await fetch(api + "/v1/verify", { method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ secret, token: response, action: "signup" }) });
      const verdict = await check.json();
      res.writeHead(verdict.success ? 200 : 412, { "Content-Type": "text/html; charset=utf-8" })
        .end(`<p id="result">${verdict.success ? "angemeldet" : "abgewiesen"} ${verdict.form ?? ""}</p>`);
    } else if (path === "/" ) {
      const form = new URL(req.url, "http://x").searchParams.get("form");
      res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" }).end(`<!doctype html><html lang="de"><title>Gartenpost</title>
<form method="post" action="/signup"><input name="email" value="alex@example.org">
<div class="cf-turnstile" data-sitekey="${sitekey}" data-action="signup" data-form="${form}"></div>
<button>Anmelden</button></form><script src="${url}/api.js" async></script>`);
    } else res.writeHead(404).end();
  });
  const url = "http://127.0.0.1:" + server.address().port;
  return {
    url, admin: "http://" + admin,
    // the same page under a host name the integration does not list
    foreign: url.replace("127.0.0.1", "localhost"),
    async close() {
      server.closeAllConnections();
      server.close();
      if (child.kill()) await once(child, "exit");
      rmSync(dir, { recursive: true });
    },
  };
}

const escape = text => String(text).replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);

test("a server asks for the refusals per website, form and step", async ({ page, request }) => {
  test.setTimeout(90_000);
  const service = await host();
  try {
    const field = page.locator('[name="cf-turnstile-response"]');
    // a copy of the form on another website: the check is refused when it starts, and repeated by the widget
    let refused = 0;
    page.on("response", r => { if (r.url().endsWith("/v1/challenge") && r.status() === 403) refused++; });
    await page.goto(service.foreign + "/?form=footer");
    await expect.poll(() => refused, { timeout: 40_000 }).toBe(4);
    // the own website: one signup passes, then the same token is sent a second time
    await page.goto(service.url + "/?form=popup");
    await expect(field).toHaveValue(/.+/);
    const used = await field.inputValue();
    await page.getByRole("button").click();
    await expect(page.locator("#result")).toHaveText("angemeldet popup");
    const again = await request.post(service.url + "/signup", { form: { "cf-turnstile-response": used } });
    expect(await again.text()).toContain("abgewiesen");

    const headers = { Authorization: "Bearer " + token };
    const answer = await request.get(service.admin + "/admin/v1/rejections", { headers });
    expect(answer.status()).toBe(200);
    const { rows } = await answer.json();
    const short = rows.map(r => [r.hostname, r.form, r.step, r.reason, r.count]).sort();
    expect(short).toEqual([
      ["127.0.0.1", "popup", "submit", "used", 1],
      ["localhost", "footer", "check", "bad_origin", 1],
      ["localhost", "footer", "check", "retry", 3],
    ]);
    for (const row of rows) expect(Object.keys(row).sort()).toEqual(["count", "day", "form", "hostname", "integration", "reason", "step"]);

    // The picture for the record: the answer as a table. It is evidence, not a page of the product.
    if (process.env.SHOTS && test.info().project.name === "chromium") {
      const words = { check: "Prüfung gestartet", submit: "Anmeldung abgeschickt", bad_origin: "fremde Website",
        retry: "automatisch wiederholt (einmal gezählt)", used: "schon verwendet" };
      const day = ms => new Date(ms).toLocaleDateString("de-DE", { timeZone: "UTC" });
      const body = rows.map(r => [day(r.day), r.hostname, r.form, words[r.step], words[r.reason] ?? r.reason, r.count]);
      await page.setViewportSize({ width: 900, height: 340 });
      await page.setContent(`<!doctype html><meta charset="utf-8"><style>
body{font:15px system-ui,sans-serif;margin:24px;background:#fff;color:#111}
table{border-collapse:collapse;width:100%}th,td{text-align:left;padding:8px 10px;border-bottom:1px solid #ccc}
.note{color:#555}</style>
<h2>Antwort an den Newsletter-Server: Abweisungen je Tag</h2>
<p><b>Hier prüfen:</b> Website, Formular und Schritt sind getrennt; drei Wiederholungen stehen für sich und zählen nicht als Abweisung.</p>
<table><tr>${["Tag", "Website", "Formular", "Schritt", "Grund", "Anzahl"].map(h => `<th>${h}</th>`).join("")}</tr>
${body.map(cells => `<tr>${cells.map(c => `<td>${escape(c)}</td>`).join("")}</tr>`).join("")}</table>
<p class="note">Beleg aus einem Testlauf mit erfundenen Daten. Keine Oberfläche des Produkts.</p>`);
      await page.screenshot({ path: process.env.SHOTS + "/rejections-answer.png", fullPage: true });
    }
  } finally {
    await service.close();
  }
});
