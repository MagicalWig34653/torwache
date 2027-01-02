// The real service with an empty database, a visitor and a virtual passkey, for the management page specs.
import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

async function freePort() {
  const server = createServer().listen(0, "127.0.0.1");
  await once(server, "listening");
  const { port } = server.address();
  server.close();
  return port;
}

// a request of the signed-in person, from inside the management page
export const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(path, { method, headers: { "Content-Type": "application/json" }, body });
  if (!answer.ok) throw Error(`${method} ${path}: ${answer.status}`);
  return answer.status === 204 ? null : answer.json();
}, [method, path, body && JSON.stringify(body)]);

export async function service() {
  const dir = mkdtempSync(join(tmpdir(), "admin-"));
  writeFileSync(join(dir, "key"), "k".repeat(32));
  const port = await freePort();
  const page = `http://localhost:${port}`;
  const program = fileURLToPath(new URL("../target/debug/torwache", import.meta.url));
  const env = {
      TORWACHE_CONFIG: join(dir, "config"), TORWACHE_KEY_FILE: join(dir, "key"),
      TORWACHE_DB_FILE: join(dir, "torwache.db"), TORWACHE_LIST_DIR: join(dir, "lists"),
      TORWACHE_ADDRESS: "127.0.0.1:0", TORWACHE_ADMIN_ADDRESS: `127.0.0.1:${port}`,
      TORWACHE_ADMIN_TOKEN_FILE: join(dir, "admin_token"), TORWACHE_ADMIN_ORIGIN: page,
      TORWACHE_LIST_TOR: "off", TORWACHE_LIST_SPAMHAUS_DROP: "off", TORWACHE_LIST_DATACENTER: "off",
      TORWACHE_DNS_SERVER: "127.0.0.1:9", TORWACHE_PUBLIC_URL: "https://check.example.org",
  };
  const child = spawn(program, [], { env });
  writeFileSync(join(dir, "config"), "");
  let api, setup, log = "";
  for await (const line of createInterface({ input: child.stderr })) {
    log += line + "\n";
    setup ??= line.match(/(http:\/\/localhost:\d+\/setup\?code=\S+)/)?.[1];
    api ??= line.match(/torwache listening on ([^,\s]+)/)?.[1];
    if (api && setup) break;
  }
  if (!setup) throw Error(log);
  child.stderr.resume();
  return {
    page, setup, dir, api: `http://${api}`,
    addActiveDomains(...names) {
      // Seed checked domains. The service's DNS checks are covered by the Rust integration tests.
      const database = new DatabaseSync(join(dir, "torwache.db"), { timeout: 5000 });
      const insert = database.prepare("INSERT INTO domains VALUES (?, 1, ?, ?, '{}')");
      const now = Date.now();
      for (const name of names) insert.run(name, now, now);
      database.close();
    },
    recoveryLink: () => execFileSync(program, ["recovery-link"], { env, encoding: "utf8" }).match(/http:\S+/)[0],
    // lets `days` pass: everything written so far moves that far into the past
    age(days) {
      const database = new DatabaseSync(join(dir, "torwache.db"), { timeout: 5000 });
      for (const table of ["changes", "numbers"]) database.exec(`UPDATE ${table} SET time_ms = time_ms - ${days * 86_400_000}`);
      database.close();
    },
    async close() {
      if (child.kill()) await once(child, "exit");
      rmSync(dir, { recursive: true });
    },
  };
}

/** One visitor: challenge, work, solution and the check by the operator's server. */
export async function visit(request, { api, sitekey, secret, wait = true }) {
  const headers = { Origin: "https://www.example.org" };
  // A visitor who is meant to be too fast has to send before the minimum time is over. The work
  // takes a random while, so a task that took too long on a slow machine is dropped, not sent.
  // A dropped task is still counted by the service, so the number of them goes back to the caller.
  let issued, nonce, started;
  let dropped = -1;
  do {
    dropped++;
    started = Date.now();
    issued = await (await request.post(api + "/v1/challenge", { headers, data: { sitekey, action: "contact" } })).json();
    nonce = 0;
    const zeros = () => {
      let bits = 0;
      for (const byte of createHash("sha256").update(`${issued.challenge}:${nonce}`).digest()) {
        bits += Math.clz32(byte) - 24;
        if (byte) break;
      }
      return bits;
    };
    while (zeros() < issued.bits) nonce++;
  } while (!wait && Date.now() - started > issued.min_age_ms / 2);
  if (wait) await new Promise((done) => setTimeout(done, issued.min_age_ms + 100));
  const solved = await (await request.post(api + "/v1/solve", { headers, data: { challenge: issued.challenge, nonce } })).json();
  if (solved.token) await request.post(api + "/v1/verify", { data: { secret, token: solved.token, action: "contact" } });
  return { ...solved, dropped };
}

export async function passkeys(page) {
  const session = await page.context().newCDPSession(page);
  await session.send("WebAuthn.enable");
  const { authenticatorId } = await session.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2", transport: "internal", hasResidentKey: true,
      hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true,
    },
  });
  // the device with the passkeys gets lost
  return () => session.send("WebAuthn.clearCredentials", { authenticatorId });
}
