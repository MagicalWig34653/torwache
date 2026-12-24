import { test, expect } from "./e2e-system-links.mjs";
import { fixture } from "./fixture.mjs";

let host;
test.beforeEach(async () => { host = await fixture(); });
test.afterEach(async () => { await host.close(); });

const field = '[name="cf-turnstile-response"]';
const running = "Sicherheitsprüfung läuft …";
const done = "Sicherheitsprüfung abgeschlossen.";
const retry = "Die Sicherheitsprüfung klappt gerade nicht. Ihre Eingaben bleiben erhalten, wir versuchen es gleich noch einmal.";
const failure = "Die Sicherheitsprüfung ist nicht möglich. Bitte rufen Sie uns an oder schreiben Sie uns eine E-Mail.";
const message = "Wann beginnt die nächste Gartenführung?";

async function fill(page, delay = 0) {
  await page.keyboard.press("Tab");
  await expect(page.locator("#email")).toBeFocused();
  await page.keyboard.type("alex@example.org", {delay});
  await page.keyboard.press("Tab");
  if (delay) await page.keyboard.type(message, {delay});
  else await page.keyboard.insertText(message);
}

async function submit(page) {
  await expect(page.getByRole("button")).toBeEnabled();
  // On macOS WebKit, Option-Tab includes controls skipped by standard Tab.
  const fullKeyboard = process.platform === "darwin" && page.context().browser().browserType().name() === "webkit";
  await page.keyboard.press(fullKeyboard ? "Alt+Tab" : "Tab");
  await expect(page.getByRole("button")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.locator("#result")).toContainText("angekommen");
}

async function shot(page, name) {
  if (process.env.SHOTS && test.info().project.name === "chromium") await page.screenshot({path: process.env.SHOTS + "/" + name + ".png", fullPage:true});
}

for (const width of [1280, 390]) for (const scheme of ["light", "dark"]) {
  const name = width + "-" + scheme;
  test("drop-in " + name, async ({ page, browserName, request }) => {
    await page.setViewportSize({width, height: 844});
    await page.emulateMedia({colorScheme:scheme});
    if (browserName === "chromium" && width === 390) {
      const session = await page.context().newCDPSession(page);
      await session.send("Emulation.setCPUThrottlingRate", {rate:4});
      await session.send("Network.enable");
      await session.send("Network.emulateNetworkConditions", {
        offline:false, latency:100, downloadThroughput:64000, uploadThroughput:32000,
      });
    }
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    await page.addInitScript(() => {
      new MutationObserver((_, observer) => {
        const line = document.querySelector(".cf-turnstile [role=status]");
        const token = document.querySelector('[name="cf-turnstile-response"]');
        if (line && token) {
          window.whenCreated = {status: line.textContent, token: token.value};
          observer.disconnect();
        }
      }).observe(document, {childList: true, subtree: true});
    });
    const challenge = page.waitForRequest("**/v1/challenge", {timeout: 5000});
    const script = page.waitForResponse(r => r.url().endsWith("/api.js"));
    await page.goto(host.url);
    expect((await script).status()).toBe(200);
    expect((await request.post(host.url + "/contact")).status()).toBe(412);
    const status = page.locator(".cf-turnstile [role=status]");
    await expect(status).toHaveAttribute("aria-live","polite");
    // Status line and token start empty; checking the live page later would depend on machine speed.
    expect(await page.evaluate(() => window.whenCreated)).toEqual({status: "", token: ""});
    await shot(page, name + "-empty");
    expect((await challenge).postDataJSON()).toMatchObject({sitekey:host.sitekey, action:"contact", automation:true});
    await expect(page.getByRole("button")).toHaveText("Senden nach der Prüfung möglich");
    await status.filter({hasText:running}).waitFor();
    await shot(page, name + "-running");
    await expect(status).toHaveText(done);
    expect(await status.ariaSnapshot()).toContain(done);
    await expect(page.locator(field)).toHaveValue(/.+/);
    await shot(page, name + "-open");
    await fill(page);
    await shot(page, name + "-ready");
    await submit(page);
    await expect(status).toBeHidden();
    await shot(page, name + "-success");
    expect(errors).toEqual([]);
  });
}

// One start flag hides `navigator.webdriver`; headless Chromium still names itself. A browser
// that people use never does, so it must not be reported.
for (const {name, userAgent, automation} of [
  {name: "headless Chromium hiding the webdriver flag is still reported", automation: true},
  {name: "an ordinary browser is not reported as automated", automation: false,
    userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"},
]) test(name, async ({playwright, browserName}) => {
  test.skip(browserName !== "chromium", "the start flag belongs to Chromium");
  const browser = await playwright.chromium.launch({args: ["--disable-blink-features=AutomationControlled"]});
  try {
    const page = await browser.newPage({userAgent});
    const challenge = page.waitForRequest("**/v1/challenge");
    await page.goto(host.url);
    expect(await page.evaluate(() => navigator.webdriver)).toBe(false);
    expect((await challenge).postDataJSON()).toMatchObject({automation});
  } finally {
    await browser.close();
  }
});

test("ready immediately after typing at normal speed", async ({page}) => {
  const challenge = page.waitForRequest("**/v1/challenge", {timeout:5000});
  await page.goto(host.url);
  await challenge;
  await fill(page, 85);
  // No assertion retry or wait for the token after the final keystroke.
  expect(await page.locator(field).inputValue()).not.toBe("");
  expect(await page.getByRole("button").isEnabled()).toBe(true);
  await shot(page, "typed");
  await submit(page);
});

test("early native submit explains the next step and sends only on confirmation", async ({page}) => {
  await page.setViewportSize({width:390,height:844});
  const posts = [];
  page.on("request", r => { if (r.url() === host.url + "/contact") posts.push(r); });
  await page.goto(host.url + "/native");
  await expect(page.locator("script")).toHaveCount(1);
  await fill(page);
  const status = page.locator(".cf-turnstile [role=status]");
  await shot(page, "native-before");
  await page.getByRole("button").click();
  expect(await status.innerText()).toBe("Noch nicht gesendet. Die Sicherheitsprüfung läuft …");
  await shot(page, "native-early");
  await expect(status).toHaveText("Sicherheitsprüfung abgeschlossen. Bitte senden Sie das Formular noch einmal.");
  await expect(page.locator("#message")).toHaveValue(message);
  await shot(page, "native-ready");
  expect(posts).toHaveLength(0);
  await page.getByRole("button").click();
  await expect(page.getByText(/Vielen Dank/)).toBeVisible();
  expect(posts).toHaveLength(1);
  await shot(page, "native-success");
});

// Simulate elapsed time on return without replacing browser timers. The real
// service measures the minimum solve time independently of the page's clock.
async function restoreAfter(page, elapsed) {
  await page.evaluate(ms => {
    const now = Date.now;
    Date.now = () => now() + ms;
    window.dispatchEvent(new Event("pageshow"));
  }, elapsed);
}

test("a hidden form starts on opening and renews only after use", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.evaluate(sitekey => {
    document.querySelector("form").hidden = true;
    turnstile.render(".cf-turnstile", {sitekey});
  }, host.sitekey);
  const token = page.locator(field);
  await page.locator("form").evaluate(form => form.hidden = false);
  await expect(token).toHaveValue(/.+/);
  const challenges = [];
  page.on("request", r => { if (r.url().endsWith("/challenge")) challenges.push(r); });
  await restoreAfter(page, 241000);
  await expect(token).toHaveValue("");
  expect(challenges).toHaveLength(0);
  await fill(page);
  await expect(token).toHaveValue(/.+/);
  await restoreAfter(page, 241000);
  await expect(token).toHaveValue("");
  await expect(token).toHaveValue(/.+/);
  expect(challenges).toHaveLength(2);
});

test("English status follows the language of the enclosing form", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.evaluate(sitekey => {
    document.querySelector("form").lang = "en-GB";
    turnstile.render(".cf-turnstile", {sitekey});
  }, host.sitekey);
  const status = page.locator(".cf-turnstile [role=status]");
  await expect(status).toHaveAttribute("lang", "en");
  await expect(status).toHaveText("Security check in progress …");
  await expect(status).toHaveText("Security check complete.");
});

test("explicit execution, reset, callbacks and time after sleep", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await expect(page.locator(field)).toHaveCount(0);
  const challenges = [];
  page.on("request", r => { if (r.url().endsWith("/challenge")) challenges.push(r); });
  const id = await page.evaluate(sitekey => {
    window.calls = [];
    return turnstile.render(".cf-turnstile", {
      sitekey, execution:"execute", callback: token => calls.push(token),
      "expired-callback": () => calls.push("expired"),
      "error-callback": () => calls.push("error"),
    });
  }, host.sitekey);
  await fill(page);
  await expect(page.locator(field)).toHaveValue("");
  await page.evaluate(id => {
    turnstile.execute(id);
    turnstile.reset(id);
    turnstile.execute(".cf-turnstile");
  }, id);
  const token = page.locator(field);
  await expect(token).toHaveValue(/.+/);
  const first = await token.inputValue();
  expect(await page.evaluate(() => calls)).toEqual([first]);
  expect(challenges).toHaveLength(1);
  await restoreAfter(page, 241000);
  await expect(token).toHaveValue("");
  await expect(token).toHaveValue(/.+/);
  const second = await token.inputValue();
  expect(second).not.toEqual(first);
  await restoreAfter(page, 459000);
  await expect(token).toHaveValue("");
  await expect(token).toHaveValue(/.+/);
  expect(await page.evaluate(() => calls)).toEqual([first,"expired",second,"expired",await token.inputValue()]);
  await page.evaluate(() => turnstile.reset());
  await expect(token).toHaveValue("");
  await host.stop();
  await page.evaluate(() => turnstile.execute());
  await expect(page.locator(".cf-turnstile")).toHaveText(retry);
  expect(await page.evaluate(() => calls.at(-1))).toEqual("error");
});

test("three forms on one page: loaded on demand, getResponse, isExpired and remove as in Turnstile", async ({page}) => {
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.goto(host.url + "/three");
  expect(await page.evaluate(() => load())).toBe(true);
  const ids = await page.evaluate(sitekey => ["#w1", "#w2", "#w3"].map(at => turnstile.render(at, {sitekey})), host.sitekey);
  expect(new Set(ids).size).toBe(3);
  for (const n of [1, 2, 3]) await expect(page.locator(`#w${n} ${field}`)).toHaveValue(/.+/);
  const tokens = await page.evaluate(ids => ids.map(id => turnstile.getResponse(id)), ids);
  for (const [i, n] of [1, 2, 3].entries()) expect(tokens[i]).toBe(await page.locator(`#w${n} ${field}`).inputValue());
  expect(new Set(tokens).size).toBe(3);
  expect(await page.evaluate(id => turnstile.isExpired(id), ids[0])).toBe(false);
  expect(await page.evaluate(() => turnstile.getResponse())).toBe(tokens[0]);

  await page.evaluate(id => turnstile.remove(id), ids[1]);
  await expect(page.locator("#w2")).toBeEmpty();
  expect(await page.evaluate(id => [turnstile.getResponse(id), turnstile.isExpired(id)], ids[1])).toEqual([undefined, undefined]);
  await page.evaluate(id => { turnstile.execute(id); turnstile.reset(id); }, ids[1]);
  await page.locator("#m2").fill("still no widget");
  await expect(page.locator("#w2")).toBeEmpty();
  // Rendering again into the same place gives a new widget, never a second one under an old id.
  const again = await page.evaluate(sitekey => turnstile.render("#w2", {sitekey}), host.sitekey);
  expect(ids).not.toContain(again);
  await expect(page.locator(`#w2 ${field}`)).toHaveValue(/.+/);
  expect(errors).toEqual([]);
});

test("service outage, retry, recovery on input and failed submission", async ({page}) => {
  test.setTimeout(60000);
  await page.setViewportSize({width:390,height:844});
  await page.emulateMedia({colorScheme:"dark"});
  await page.goto(host.url);
  await host.stop();
  await fill(page);
  const status = page.locator(".cf-turnstile");
  await expect(status).toHaveText(retry);
  await shot(page, "retry");
  await expect(status).toHaveText(failure, {timeout:35000});
  await expect(page.locator("button canvas.torwache-seal")).toHaveAttribute("data-state", "unavailable");
  await shot(page, "failure");
  await host.start();
  await page.keyboard.type(" ");
  await expect(page.getByRole("button")).toBeEnabled();
  await expect(status).toHaveText(done);
  await shot(page, "recovered");
  await host.stop();
  await page.getByRole("button").click();
  await expect(page.locator("#rejected")).toBeVisible();
  await expect(page.locator("#message")).toHaveValue(message + " ");
  await expect(status).toHaveText(retry);
  await expect(page.getByRole("button")).toBeDisabled();
  await expect(page.locator("main")).not.toContainText("Bitte senden");
  await expect(page.getByRole("button")).toHaveText("Senden nach der Prüfung möglich");
  await shot(page, "submit-failure");
  await host.start();
  await page.locator("#message").focus();
  await expect(page.getByRole("button")).toBeEnabled();
  await expect(page.locator("#result")).toContainText("Bitte senden Sie noch einmal.");
  await expect(page.locator("#rejected")).toBeHidden();
  await expect(status).toHaveText(done);
  await shot(page, "submit-ready");
  await submit(page);
  await expect(status).toBeHidden();
  await expect(page.locator("#result")).toHaveText("Vielen Dank! Ihre Nachricht ist angekommen.");
  await shot(page, "resubmitted");
});

test("contact alternatives without scripts", async ({browser}) => {
  const page = await browser.newPage({javaScriptEnabled:false, viewport:{width:640,height:844}});
  await page.goto(host.url);
  await expect(page.getByText(/Ohne JavaScript/)).toBeVisible();
  await shot(page, "no-script");
  await expect(page.locator("a[href^='tel:']")).toBeVisible();
  await expect(page.locator("a[href^='mailto:']")).toBeVisible();
  await page.close();
});

test("shared protocol vector in the real worker", async ({page}) => {
  const {vector} = host;
  const solution = page.waitForRequest("**/vector/solve");
  await page.goto(host.url + "/vector");
  await fill(page);
  expect((await solution).postDataJSON()).toEqual({challenge:vector.challenge,nonce:vector.nonce});
});

test("siteverify accepts multipart form data and reports replay", async ({request,page}) => {
  await page.goto(host.url);
  await fill(page);
  await expect(page.locator(field)).toHaveValue(/.+/);
  const multipart = {secret:"local-test-secret-only",response:await page.locator(field).inputValue()};
  const check = () => request.post(host.api + "/turnstile/v0/siteverify", {multipart}).then(r => r.json());
  expect(await check()).toEqual({success:true,"error-codes":[],hostname:"127.0.0.1",action:"contact"});
  expect(await check()).toEqual({success:false,"error-codes":["timeout-or-duplicate"]});
});

test("guest route, quick silent check and layout at narrow widths", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.setViewportSize({width:320,height:844});
  await page.addStyleTag({content:"html {font-size:200%}"});
  await page.evaluate(async ({api,sitekey}) => {
    const script = document.createElement("script");
    script.src = "/guest.js?render=explicit";
    script.dataset.apiBase = api + "/v1/";
    await new Promise((resolve, reject) => {
      script.onerror = reject;
      script.onload = resolve;
      document.head.appendChild(script);
    });
    turnstile.render(".cf-turnstile", {sitekey});
  }, {api:host.api,sitekey:"sk_guest_0002"});
  await expect(page.locator(field)).toHaveValue(/.+/);
  await expect(page.locator(".cf-turnstile [role=status]")).toBeEmpty();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
});

test("retry due while hidden resumes on return, reset clears pending text", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await host.stop();
  await page.evaluate(sitekey => {
    turnstile.render(".cf-turnstile", {sitekey, execution:"execute"});
    turnstile.execute();
  }, host.sitekey);
  const status = page.locator(".cf-turnstile [role=status]");
  await expect(status).toHaveText(retry);
  await page.evaluate(() => {
    Object.defineProperty(document, "hidden", {configurable:true, value:true});
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await host.start();
  await page.waitForTimeout(2300);
  await expect(page.locator(field)).toHaveValue("");
  await page.evaluate(() => {
    delete document.hidden;
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await expect(status).toHaveText(done);
  await page.evaluate(() => { turnstile.reset(); turnstile.execute(); });
  await status.filter({hasText:running}).waitFor();
  await page.evaluate(() => turnstile.reset());
  await expect(status).toBeEmpty();
  await expect(page.locator(field)).toHaveValue("");
  await shot(page, "reset");
});

test("submitted hidden forms stop refreshing", async ({page}) => {
  await page.clock.install();
  await page.goto(host.url);
  await fill(page);
  await submit(page);
  const requests = [];
  page.on("request", r => requests.push(r.url()));
  await page.clock.fastForward(241000);
  await expect(page.locator(field)).toHaveValue("");
  await page.evaluate(() => window.dispatchEvent(new Event("pageshow")));
  await page.waitForTimeout(100);
  expect(requests).toEqual([]);
});

async function receipt(page) {
  await page.fill("#email", "alex@example.org");
  await page.fill("textarea", message);
  await page.locator("button").click();
  await expect(page.locator("body")).toContainText("angekommen");
}

// Playwright switches the back/forward cache off, so this test starts its own Chromium with it.
test("back from the back/forward cache solves anew and can be sent again", async ({browserName, playwright}) => {
  test.skip(browserName !== "chromium", "the cache is only available in this Chromium");
  const browser = await playwright.chromium.launch({channel: "chromium", ignoreDefaultArgs: ["--disable-back-forward-cache"]});
  try {
    const page = await browser.newPage();
    await page.addInitScript(() => addEventListener("pageshow", e => { window.restored = e.persisted; }));
    await page.goto(host.url + "/native");
    await expect(page.locator(field)).toHaveValue(/.+/);
    const first = await page.locator(field).inputValue();
    await receipt(page);
    await page.goBack({waitUntil: "commit"});
    await expect.poll(() => page.evaluate(() => window.restored)).toBe(true);
    await expect(page.locator(field)).toHaveValue(/.+/);
    await expect(page.locator(field)).not.toHaveValue(first);
    await shot(page, "back-solved-anew");
    await receipt(page);
    await shot(page, "back-sent-again");
  } finally {
    await browser.close();
  }
});

test("a restored page discards the token, a manual widget waits for execute", async ({page}) => {
  await page.goto(host.url + "/native");
  await expect(page.locator(field)).toHaveValue(/.+/);
  await page.evaluate(sitekey => {
    const box = document.createElement("div");
    box.id = "manual";
    document.body.append(box);
    window.expiredCalls = 0;
    turnstile.render(box, {sitekey, execution: "execute", "expired-callback": () => window.expiredCalls++});
    turnstile.execute(box);
  }, host.sitekey);
  const form = page.locator("form " + field);
  const manual = page.locator("#manual " + field);
  await expect(manual).toHaveValue(/.+/);
  const first = await form.inputValue();

  // an ordinary pageshow keeps the token
  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pageshow", {persisted: false})));
  await expect(form).toHaveValue(first);

  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pageshow", {persisted: true})));
  await expect(manual).toHaveValue("");
  expect(await page.evaluate(() => window.expiredCalls)).toBe(1);
  await expect(form).toHaveValue(/.+/);
  await expect(form).not.toHaveValue(first);
  await expect(manual).toHaveValue("");
  await page.evaluate(() => turnstile.execute("#manual"));
  await expect(manual).toHaveValue(/.+/);
  await receipt(page);
});

test("status presentation keeps important messages visible", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.evaluate(() => turnstile.render(".cf-turnstile", {status:"screen-reader"}));
  const line = page.locator(".cf-turnstile [role=status]");
  await expect(line).toHaveText(running);
  await expect(line).toHaveCSS("clip-path", "inset(50%)");
  expect(await line.ariaSnapshot()).toContain(running);
  await expect(line).toHaveText(done);
  await expect(line).toHaveCSS("clip-path", "inset(50%)");
  expect(await line.ariaSnapshot()).toContain(done);
  await host.stop();
  await page.evaluate(() => turnstile.reset());
  await expect(line).toHaveText(retry);
  await expect(line).toHaveCSS("clip-path", "none");
  await expect(line).toHaveAttribute("data-state", "retry");
});

test("status presentation never hides the request to submit again", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.evaluate(() => {
    turnstile.render(".cf-turnstile", {status:"screen-reader"});
    document.querySelector("form").dispatchEvent(new Event("submit", {cancelable:true}));
  });
  const line = page.locator(".cf-turnstile [role=status]");
  await expect(line).toHaveAttribute("data-state", "blocked");
  await expect(line).toHaveCSS("clip-path", "none");
  await expect(line).toHaveAttribute("data-state", "resubmit");
  await expect(line).toContainText("noch einmal");
  await expect(line).toHaveCSS("clip-path", "none");
});

test("status presentation supports CSS and resets after completion", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.addStyleTag({content:".torwache-status[data-state=running] { font-weight: 700 }"});
  await page.evaluate(() => turnstile.render(".cf-turnstile", {status:"hide-complete"}));
  const line = page.locator(".cf-turnstile [role=status]");
  await expect(line).toHaveText(running);
  await expect(line).toHaveCSS("font-weight", "700");
  await expect(line).toHaveCSS("clip-path", "none");
  await expect(line).toHaveText(done);
  await expect(line).toHaveCSS("clip-path", "inset(50%)");
  expect(await line.ariaSnapshot()).toContain(done);
  await page.evaluate(() => turnstile.reset());
  await expect(line).toBeEmpty();
  await expect(line).toHaveAttribute("data-state", "idle");
  await expect(line).toHaveText(running);
  await expect(line).toHaveCSS("clip-path", "none");
  await expect(line).toHaveText(done);
  await fill(page);
  await submit(page);
});

for (const width of [390, 1280]) for (const scheme of ["light", "dark"]) {
  const name = "newsletter-" + width + "-" + scheme;
  test("newsletter snippet hides completion " + name, async ({page}) => {
    await page.setViewportSize({width, height:844});
    await page.emulateMedia({colorScheme:scheme});
    await page.goto(host.url + "/newsletter");
    const line = page.locator(".torwache-status");
    await page.getByLabel("Ihre E-Mail-Adresse").fill("alex@example.org");
    await expect(line).toHaveText(running);
    await expect(line).toHaveCSS("clip-path", "none");
    await expect(line).toHaveCSS("font-weight", "600");
    await shot(page, name + "-running");
    await expect(line).toHaveText(done);
    await expect(line).toHaveCSS("clip-path", "inset(50%)");
    expect(await line.ariaSnapshot()).toContain(done);
    await expect(page.locator(".cf-turnstile")).toHaveCSS("height", "0px");
    await shot(page, name + "-ready");
    await page.getByRole("button", {name:"Newsletter abonnieren"}).click();
    await expect(page.getByText("Vielen Dank für Ihre Anmeldung.")).toBeVisible();
    await shot(page, name + "-success");
  });
}

test("newsletter resubmission at 200% text size on a narrow phone", async ({page}) => {
  await page.setViewportSize({width:320, height:844});
  await page.goto(host.url + "/newsletter");
  await page.addStyleTag({content:"html {font-size:200%}"});
  await page.getByLabel("Ihre E-Mail-Adresse").fill("alex@example.org");
  const button = page.getByRole("button");
  await button.focus();
  await page.keyboard.press("Enter");
  const line = page.locator(".torwache-status");
  await expect(line).toHaveAttribute("data-state", "resubmit");
  await expect(line).toHaveCSS("clip-path", "none");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
  const lines = await button.evaluate(element => {
    const style = getComputedStyle(element);
    const padding = parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
    return Math.round((element.clientHeight - padding) / parseFloat(style.lineHeight));
  });
  expect(lines).toBeLessThanOrEqual(2);
  await shot(page, "newsletter-320-resubmit");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Vielen Dank für Ihre Anmeldung.")).toBeVisible();
});

test("status transitions preserve the page's inline formatting", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.evaluate(() => {
    turnstile.render(".cf-turnstile", {status:"screen-reader"});
    const line = document.querySelector(".torwache-status");
    line.style.color = "purple";
    line.style.width = "80%";
  });
  const line = page.locator(".torwache-status");
  await expect(line).toHaveText(done);
  await expect(line).toHaveCSS("color", "rgb(128, 0, 128)");
  await expect(line).toHaveCSS("width", "1px");
  await page.evaluate(() => turnstile.reset());
  expect(await line.evaluate(el => el.style.width)).toBe("80%");
  await expect(line).toHaveCSS("color", "rgb(128, 0, 128)");
});

test("the settings hide the done message; an attribute on the form wins", async ({ page }) => {
  await host.close();
  host = await fixture("quiet");
  const line = page.locator(".torwache-status");
  const hidden = () => line.evaluate(e => e.style.width === "1px" && e.style.position === "absolute");
  const solved = async () => {
    await expect(page.locator(field)).toHaveValue(/./);
    await expect(line).toHaveText(done);
  };
  await page.goto(host.url);
  await solved();
  expect(await hidden()).toBe(true);
  await page.goto(host.url + "/explicit");
  await page.evaluate(() => turnstile.render(".cf-turnstile", {sitekey: "sk_contact_0001", action: "contact", status: "visible"}));
  await solved();
  expect(await hidden()).toBe(false);
});

const seal = "button canvas.torwache-seal";
// The seal is drawn on a canvas: count painted pixels instead of comparing images.
const painted = locator => locator.evaluate(canvas =>
  canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data.filter((v, i) => i % 4 === 3 && v > 40).length);

test("the seal sits in the submit button and follows the check", async ({page}) => {
  await page.goto(host.url);
  const mark = page.locator(seal);
  await expect(mark).toHaveAttribute("data-state", "done");
  // The page replaced the button text when the token arrived; the seal stays.
  await expect(page.getByRole("button")).toHaveText("Nachricht senden");
  await expect(page.getByRole("button", {name: "Nachricht senden", exact: true})).toHaveCount(1);
  await expect(mark).toHaveCount(1);
  await expect(mark).toHaveAttribute("aria-hidden", "true");
  expect(await mark.boundingBox()).toMatchObject({width: 42, height: 42});
  expect(await painted(mark)).toBeGreaterThan(500);
  await page.evaluate(() => turnstile.remove());
  await expect(mark).toHaveCount(0);
});

test("the seal can be restyled by the page's stylesheet", async ({page}) => {
  await page.goto(host.url);
  await page.addStyleTag({content: "button .torwache-seal { width: 30px; height: 30px; color: rgb(200, 0, 0) }"});
  const mark = page.locator(seal);
  await expect(mark).toHaveAttribute("data-state", "done");
  expect(await mark.boundingBox()).toMatchObject({width: 30, height: 30});
  // Redrawn at the new size and in the new colour.
  await expect.poll(() => mark.evaluate(canvas => {
    const data = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
    let red = 0, other = 0;
    for (let i = 0; i < data.length; i += 4) if (data[i + 3] > 100) data[i] > 150 && data[i + 1] < 60 ? red++ : other++;
    return canvas.width === Math.round(30 * devicePixelRatio) && red > other;
  })).toBe(true);
});

test("the seal can be switched off per form", async ({page}) => {
  await page.goto(host.url + "/explicit");
  await page.evaluate(sitekey => turnstile.render(".cf-turnstile", {sitekey, action: "contact", seal: "off"}), host.sitekey);
  await expect(page.locator(field)).toHaveValue(/.+/);
  await expect(page.locator("canvas")).toHaveCount(0);
  await page.evaluate(sitekey => {
    turnstile.remove();
    const element = document.querySelector(".cf-turnstile");
    element.dataset.seal = "off";
    turnstile.render(element, {sitekey, action: "contact"});
  }, host.sitekey);
  await expect(page.locator(field)).toHaveValue(/.+/);
  await expect(page.locator("canvas")).toHaveCount(0);
});

test("a submit button added later gets the seal, other buttons do not", async ({page}) => {
  await page.goto(host.url + "/three");
  await page.evaluate(async sitekey => {
    await window.load();
    const form = document.querySelector("form");
    form.insertAdjacentHTML("beforeend", '<button type="button">Abbrechen</button>');
    turnstile.render("#w1", {sitekey, action: "contact"});
    form.insertAdjacentHTML("beforeend", "<button>Senden</button>");
  }, host.sitekey);
  await expect(page.getByRole("button", {name: "Senden"}).locator("canvas")).toHaveAttribute("data-state", "done");
  await expect(page.getByRole("button", {name: "Abbrechen"}).locator("canvas")).toHaveCount(0);
});

test("the seal is animated only without reduced motion", async ({page}) => {
  await page.emulateMedia({reducedMotion: "no-preference"});
  await page.goto(host.url);
  await expect(page.locator(seal)).toHaveAttribute("data-state", "done");
  await expect.poll(() => painted(page.locator(seal))).toBeGreaterThan(500);
});

test("the seal keeps its size inside a shadow root", async ({page}) => {
  await page.goto(host.url + "/three");
  await page.evaluate(async sitekey => {
    await window.load();
    const root = document.body.appendChild(document.createElement("div")).attachShadow({mode: "open"});
    root.innerHTML = "<style>.torwache-seal { width: auto; height: auto }</style><form><div></div><button>Senden</button></form>";
    turnstile.render(root.querySelector("div"), {sitekey, action: "contact"});
  }, host.sitekey);
  const mark = page.locator(seal);
  await expect(mark).toHaveAttribute("data-state", "done");
  expect(await mark.boundingBox()).toMatchObject({width: 42, height: 42});
  await expect(mark).toHaveCSS("margin-top", "-9px");
});

test("the seal follows a theme switch of the page", async ({page}) => {
  await page.goto(host.url);
  await page.addStyleTag({content: "button { color: rgb(0, 0, 0) !important } .contrast button { color: rgb(200, 0, 0) !important }"});
  const mark = page.locator(seal);
  await expect(mark).toHaveAttribute("data-state", "done");
  const red = () => mark.evaluate(canvas => {
    const data = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
    return data.filter((v, i) => i % 4 === 0 && v > 150 && data[i + 3] > 100).length;
  });
  await page.waitForTimeout(500);
  expect(await red()).toBe(0);
  await page.evaluate(() => document.documentElement.classList.add("contrast"));
  await expect.poll(red).toBeGreaterThan(200);
});

test("a form with an id sends it, and automatic repetitions say so", async ({page}) => {
  test.setTimeout(60000);
  await page.goto(host.url + "/explicit");
  // Lose the first two attempts inside the page: intercepting the network behaves differently per browser.
  await page.evaluate(sitekey => {
    const send = window.fetch;
    window.tasks = [];
    window.solutions = [];
    let lost = 2;
    window.fetch = (url, options) => {
      const path = new URL(url, location.href).pathname;
      if (path === "/v1/solve") window.solutions.push(JSON.parse(options.body));
      if (path !== "/v1/challenge") return send(url, options);
      window.tasks.push(JSON.parse(options.body));
      return lost-- > 0 ? Promise.reject(new TypeError("offline")) : send(url, options);
    };
    document.querySelector(".cf-turnstile").setAttribute("data-form", "footer");
    window.widget = turnstile.render(".cf-turnstile", {sitekey});
  }, host.sitekey);
  // two automatic repetitions wait 2 and 5 seconds first
  await expect(page.locator(field)).toHaveValue(/.+/, {timeout: 30000});
  const tasks = () => page.evaluate(() => window.tasks.map(t => [t.form, t.retry ?? false]));
  expect(await tasks()).toEqual([["footer", false], ["footer", true], ["footer", true]]);
  expect(await page.evaluate(() => window.solutions.map(s => s.retry))).toEqual([true]);
  // a new round after a success or a reset counts again
  await page.evaluate(() => turnstile.reset(window.widget));
  await expect.poll(async () => (await tasks()).length).toBe(4);
  expect((await tasks())[3]).toEqual(["footer", false]);
});

test("a form without an id asks exactly as before", async ({page}) => {
  const task = page.waitForRequest(r => r.url().endsWith("/v1/challenge") && r.method() === "POST");
  await page.goto(host.url);
  expect(Object.keys((await task).postDataJSON()).sort()).toEqual(["action", "automation", "sitekey"]);
});
