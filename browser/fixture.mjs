import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const page = readFileSync(new URL("contact.html", import.meta.url), "utf8");
// A native form with no page script or callbacks, sharing the example's styling.
const native = page.replace(/<script>[\s\S]*?<\/script>/, "")
  .replace(/data-callback="ready" data-expired-callback="expired"/, "")
  .replace(/<button disabled>.*?<\/button>/, "<button>Nachricht senden</button>");
const receipt = native.replace(/<form[\s\S]*?<\/form>/, "<p>Vielen Dank! Ihre Nachricht ist angekommen.</p>")
  .replace(/<script .*?<\/script>/, "");
const snippet = readFileSync(new URL("newsletter.html", import.meta.url), "utf8");
const newsletter = native.replace(/<script .*?<\/script>/, "")
  .replace(/<form[\s\S]*?<\/form>/, snippet)
  .replace("Kontakt", "Newsletter").replace("Schreiben Sie uns", "Gartenpost abonnieren")
  .replace("</style>", `.torwache-status { color: var(--accent); font-weight: 600 }</style>`);
const vector = JSON.parse(readFileSync(new URL("../testvectors/protocol.json", import.meta.url)));
const secret = "local-test-secret-only";
const sitekey = "sk_contact_0001";

// The form and the verification service deliberately run on different origins.
export async function fixture(profile = "test") {
  const build = ["test", "quiet"].includes(profile) ? "debug" : "release";
  const settings = {
    test: "pow = { bits = 12 }",
    quiet: 'pow = { bits = 12 }\ndone_message = "off"',
    standard: "",
    strict: 'pow = { bits = 17 }\nautomation = { mode = "raise" }',
  };
  const dir = mkdtempSync(join(tmpdir(), "widget-"));
  writeFileSync(join(dir, "key"), "k".repeat(32));
  writeFileSync(join(dir, "secret"), secret);
  writeFileSync(join(dir, "config"), `
[integration.contact]
sitekey = "${sitekey}"
secret_file = "${dir}/secret"
hosts = ["127.0.0.1"]
${settings[profile]}

[integration.guest]
sitekey = "sk_guest_0002"
secret_file = "${dir}/guest-secret"
hosts = ["127.0.0.1"]
min_age = { seconds = 0.5 }
pow = { bits = 10 }
`);
  writeFileSync(join(dir, "guest-secret"), "guest-test-secret-only");
  let child;
  let address = "127.0.0.1:0";
  async function start() {
    child = spawn(fileURLToPath(new URL(`../target/${build}/torwache`, import.meta.url)), [], {
      env: {
        TORWACHE_CONFIG: join(dir, "config"), TORWACHE_KEY_FILE: join(dir, "key"),
        TORWACHE_DB_FILE: join(dir, "torwache.db"), TORWACHE_LIST_DIR: join(dir, "lists"),
        // no token file there: the widget tests need no management
        TORWACHE_ADDRESS: address, TORWACHE_ADMIN_TOKEN_FILE: join(dir, "admin_token"),
        TORWACHE_LIST_TOR: "off", TORWACHE_LIST_SPAMHAUS_DROP: "off", TORWACHE_LIST_DATACENTER: "off",
      }
    });
    let log = "";
    for await (const line of createInterface({input: child.stderr})) {
      const match = /listening on ([^,]+)/.exec(line);
      if (match) {
        address = match[1];
        return;
      }
      log += line;
    }
    throw Error(log);
  }
  async function stop() {
    if (child.kill()) await once(child, "exit");
  }
  await start();
  const api = "http://" + address;
  const server = createServer(async (req, res) => {
    if (req.url === "/newsletter") {
      res.writeHead(200, {"Content-Type":"text/html; charset=utf-8"}).end(newsletter);
    } else if (req.url === "/protection/v1/challenge" || req.url === "/protection/v1/solve") {
      let body = "";
      for await (const chunk of req) body += chunk;
      try {
        const response = await fetch(api + req.url.slice("/protection".length), {
          method: "POST", headers: {"Content-Type":"application/json", Origin:url}, body,
        });
        res.writeHead(response.status, {"Content-Type":"application/json"}).end(await response.text());
      } catch {
        res.writeHead(503).end();
      }
    } else if (req.url === "/vector/challenge") {
      res.writeHead(200, {"Content-Type":"application/json"}).end(JSON.stringify({
        challenge:vector.challenge, bits:vector.spec.bits, min_age_ms:vector.spec.min_age_ms,
      }));
    } else if (req.url === "/guest.js?render=explicit" || req.url === "/protection/api.js") {
      const script = await fetch(api + "/turnstile/v0/api.js");
      res.writeHead(200, {"Content-Type":"text/javascript"}).end(await script.text());
    } else if ((req.url === "/contact" || req.url === "/signup") && req.method === "POST") {
      let body = "";
      for await (const chunk of req) body += chunk;
      const response = new URLSearchParams(body).get("cf-turnstile-response") || "";
      try {
        const check = await fetch(api + "/turnstile/v0/siteverify", {
          method: "POST", body: new URLSearchParams({secret, response}),
        });
        const verdict = await check.json();
        const signup = req.url === "/signup";
        const accepted = verdict.success && verdict.hostname === "127.0.0.1" && verdict.action === (signup ? "signup" : "contact");
        if (check.ok && accepted) {
          const success = signup ? newsletter.replace(/<form[\s\S]*?<\/script>/, "<p>Vielen Dank für Ihre Anmeldung.</p>") : receipt;
          res.writeHead(200, {"Content-Type":"text/html; charset=utf-8"}).end(success);
        } else res.writeHead(check.ok ? 412 : 503).end();
      } catch {
        res.writeHead(503).end();
      }
    } else if (req.url === "/three") {
      // Three forms on one page and a loader that inserts the script on demand, as on a practice website.
      const form = n => `<form><label for="m${n}">Nachricht ${n}</label><textarea id="m${n}"></textarea><div id="w${n}"></div></form>`;
      res.writeHead(200, {"Content-Type":"text/html; charset=utf-8"}).end(`<!doctype html><html lang="de"><title>Drei Formulare</title>
${form(1)}${form(2)}${form(3)}<script>window.load = () => new Promise(done => {
  const s = document.createElement("script");
  s.src = "${api}/turnstile/v0/api.js?render=explicit";
  s.async = true;
  s.addEventListener("load", () => done(!!window.turnstile));
  document.head.append(s);
});</script>`);
    } else if (req.url === "/" || req.url === "/native" || req.url === "/explicit" || req.url === "/vector") {
      const source = api + "/turnstile/v0/api.js" + (req.url === "/explicit" ? "?render=explicit" : "");
      res.writeHead(200, {"Content-Type":"text/html; charset=utf-8"});
      const html = req.url === "/vector" ? page.replace("<script src", `<script data-api-base="${url}/vector/" src`) : page;
      res.end((req.url === "/native" ? native : html).replace("https://challenges.cloudflare.com/turnstile/v0/api.js", source)
        .replace("1x00000000000000000000AA", sitekey));
    } else res.writeHead(404).end();
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const url = "http://127.0.0.1:" + server.address().port;
  return {
    api, sitekey, vector, start, stop, url,
    async close() {
      server.close();
      await stop();
      rmSync(dir, {recursive:true});
    },
  };
}
