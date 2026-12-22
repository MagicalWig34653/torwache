import { test, expect, chromium } from "@playwright/test";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";

// The real widget solves a fixed challenge; only the two API answers are made up. They come from
// this server, because request interception breaks blob workers in WebKit.
const widget = readFileSync(new URL("../crates/verification/widget/api.js", import.meta.url));
let server, url, task, started, solved;
test.beforeAll(async () => {
  server = createServer(async (req, res) => {
    const reply = (type, body) => { res.writeHead(200, {"Content-Type": type}); res.end(body); };
    if (req.url === "/api.js") return reply("text/javascript; charset=utf-8", widget);
    if (req.url === "/v1/challenge") {
      started = Date.now();
      return reply("application/json", JSON.stringify(task));
    }
    if (req.url === "/v1/solve") {
      let body = "";
      for await (const chunk of req) body += chunk;
      solved({nonce: JSON.parse(body).nonce, ms: Date.now() - started});
      return reply("application/json", JSON.stringify({token: "token"}));
    }
    reply("text/html; charset=utf-8", "<!doctype html><form><div id=box></div></form>");
  }).listen(0, "127.0.0.1");
  await once(server, "listening");
  url = "http://127.0.0.1:" + server.address().port + "/";
});
test.afterAll(() => server.close());

const zeroBits = (challenge, nonce) =>
  Math.clz32(createHash("sha256").update(challenge + ":" + nonce).digest().readUInt32BE(0));
function firstNonce(challenge, bits) {
  for (let n = 0; ; n++) if (zeroBits(challenge, n) >= bits) return n;
}

async function solveWithWidget(page, challenge, bits) {
  task = {challenge, bits, min_age_ms: 0};
  const result = new Promise(resolve => solved = resolve);
  await page.goto(url);
  await page.addScriptTag({url: "/api.js"});
  await page.evaluate(() => window.turnstile.render("#box", {sitekey: "sk_test"}));
  return result;
}

// The solver up to v0.3: one Web Crypto call per nonce, in a worker.
function webCryptoMs(page, challenge, last) {
  return page.evaluate(async ({challenge, last}) => {
    const source = `onmessage = async ({data: {challenge, last}}) => {
      const encoder = new TextEncoder();
      const started = performance.now();
      for (let n = 0; n <= last; n += 64) {
        await Promise.all(Array.from({length: 64}, (_, i) =>
          crypto.subtle.digest("SHA-256", encoder.encode(challenge + ":" + (n + i)))));
      }
      postMessage(performance.now() - started);
    };`;
    const worker = new Worker(URL.createObjectURL(new Blob([source], {type: "text/javascript"})));
    const ms = await new Promise(resolve => {
      worker.onmessage = ({data}) => resolve(data);
      worker.postMessage({challenge, last});
    });
    worker.terminate();
    return ms;
  }, {challenge, last});
}

// About 1.3 million hashes, with the length of a real challenge: long enough that starting
// the worker does not matter.
function sample() {
  for (let i = 0; ; i++) {
    const challenge = String(i).padStart(280, "c");
    const nonce = firstNonce(challenge, 20);
    if (nonce > 1000000 && nonce < 1600000) return {challenge, nonce};
  }
}

test("finds the first nonce for every block alignment", async ({page}) => {
  test.setTimeout(180000);
  for (let length = 40; length < 110; length++) {
    const challenge = "x".repeat(length);
    const {nonce} = await solveWithWidget(page, challenge, 6);
    expect(nonce, "length " + length).toBe(firstNonce(challenge, 6));
  }
});

// Fairness budget: two more bits are four times the work, so a browser should hash about four times
// as fast as before. Chromium and Firefox are far above that, WebKit is at about four; the limit
// leaves room for the noise of a shared runner. The solver before this one reached one.
test("hashes at least three times as fast as one Web Crypto call per nonce", async ({page}) => {
  test.setTimeout(180000);
  const {challenge, nonce} = sample();
  const solved = await solveWithWidget(page, challenge, 20);
  const before = await webCryptoMs(page, challenge, nonce);
  expect(solved.nonce).toBe(nonce);
  console.log(`${test.info().project.name}: ${nonce} hashes, widget ${solved.ms} ms, Web Crypto ${before.toFixed(0)} ms, ${(before / solved.ms).toFixed(1)}x`);
  expect(solved.ms * 3).toBeLessThan(before);
});

// Lockdown modes switch the JIT off: hashing in script is then slower than Web Crypto.
test("is not slower than before without a JIT", async ({browserName}) => {
  test.skip(browserName !== "chromium", "only Chromium has the switch");
  test.setTimeout(180000);
  const browser = await chromium.launch({args: ["--js-flags=--jitless"]});
  try {
    const page = await browser.newPage();
    const {challenge, nonce} = sample();
    const solved = await solveWithWidget(page, challenge, 20);
    const before = await webCryptoMs(page, challenge, nonce);
    expect(solved.nonce).toBe(nonce);
    console.log(`jitless: widget ${solved.ms} ms, Web Crypto ${before.toFixed(0)} ms`);
    expect(solved.ms).toBeLessThan(before * 1.5);
  } finally {
    await browser.close();
  }
});
