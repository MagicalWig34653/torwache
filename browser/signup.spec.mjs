import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { chromium } from "@playwright/test";
import { test, expect } from "./e2e-system-links.mjs";
import { fixture } from "./fixture.mjs";
import { report } from "./local-report.mjs";

async function cpu(session) {
  const {processInfo} = await session.send("SystemInfo.getProcessInfo");
  return new Map(processInfo.map(p => [p.id, p.cpuTime]));
}

// A new page for each observation, a new loopback service and database per profile.
async function signup(browser, session, host, profile, name) {
  const page = await browser.newPage({viewport:{width:390, height:844}, colorScheme:"dark"});
  try {
    const before = await cpu(session);
    const challenge = page.waitForResponse("**/protection/v1/challenge");
    const start = performance.now();
    await page.goto(host.url + "/newsletter");
    const {bits, min_age_ms} = await (await challenge).json();
    // The disguised browser hides `webdriver`; it still names itself headless and is reported.
    expect(await page.evaluate(() => navigator.webdriver)).toBe(name !== "stealth");
    expect(bits).toBe(profile === "standard" ? 18 : 20);
    expect(min_age_ms).toBe(1500);
    const email = page.getByLabel("Ihre E-Mail-Adresse");
    if (name !== "browser") await email.pressSequentially("alex@example.org", {delay:85});
    else await email.fill("alex@example.org");
    await page.waitForFunction(() => document.querySelector('[name="cf-turnstile-response"]')?.value,
      null, {timeout:65000});
    const readyMs = Math.round(performance.now() - start);
    const after = await cpu(session);
    let cpuMs = 0;
    for (const [id, seconds] of after) cpuMs += (seconds - (before.get(id) ?? 0)) * 1000;
    const shots = process.env.SHOTS;
    if (shots) await page.screenshot({path:shots + "/" + profile + "-ready.png"});
    await page.getByRole("button", {name:"Newsletter abonnieren"}).click();
    await expect(page.getByText("Vielen Dank für Ihre Anmeldung.")).toBeVisible();
    if (shots) await page.screenshot({path:shots + "/" + profile + "-success.png"});
    return {bits, readyMs, cpuMs:Math.round(cpuMs)};
  } finally {
    await page.close();
  }
}

test("release signup and local policy report", async ({browser, browserName, request}) => {
  test.skip(!process.env.RELEASE_SIGNUP || browserName !== "chromium");
  test.setTimeout(1_200_000);
  const dir = test.info().project.outputDir;
  mkdirSync(dir, {recursive:true});
  const data = resolve(dir, "samples.json");
  const botData = resolve(dir, "bots.json");
  execFileSync("cargo", ["test", "--release", "--locked", "-p", "service", "--test", "policy_report", "--test", "bot_classes"], {
    stdio:"inherit", env:{...process.env, TORWACHE_TEST_REPORT:data, TORWACHE_BOT_REPORT:botData},
  });
  const results = JSON.parse(readFileSync(data, "utf8"));
  results.bots = JSON.parse(readFileSync(botData, "utf8"));
  results.form = {missing:0, confirmed:0};
  const disguised = await chromium.launch({args:["--disable-blink-features=AutomationControlled"]});
  const plain = [browser, await browser.newBrowserCDPSession()];
  const stealth = [disguised, await disguised.newBrowserCDPSession()];
  for (const profile of ["standard", "strict"]) {
    const host = await fixture(profile);
    try {
      const cases = ["browser", "typing", "stealth"].map(name => ({name, outcome:"accepted", cpuMs:[], readyMs:[]}));
      for (let round = 0; round < 3; round++) {
        expect((await request.post(host.url + "/signup")).status()).toBe(412);
        results.form.missing++;
        for (const row of cases) {
          const sample = await signup(...(row.name === "stealth" ? stealth : plain), host, profile, row.name);
          results.form.confirmed++;
          row.bits = sample.bits;
          row.cpuMs.push(sample.cpuMs);
          row.readyMs.push(sample.readyMs);
        }
      }
      results[profile].unshift(...cases);
    } finally {
      await host.close();
    }
  }
  await disguised.close();
  writeFileSync(data, JSON.stringify(results, null, 2) + "\n");
  const file = resolve(dir, "report.html");
  writeFileSync(file, report(results));
  const page = await browser.newPage();
  for (const width of [1280,390]) for (const colorScheme of ["light","dark"]) {
    await page.setViewportSize({width,height:844});
    await page.emulateMedia({colorScheme});
    await page.goto(pathToFileURL(file).href);
    await expect(page.locator("#bots tbody tr")).toHaveCount(15);
    await expect(page.locator("#browsers tbody tr")).toHaveCount(3);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
    await page.screenshot({path:resolve(dir, `report-${width}-${colorScheme}.png`), fullPage:true});
  }
  await page.close();
  console.log("Local report", file);
});
