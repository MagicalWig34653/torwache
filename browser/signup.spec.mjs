import { test, expect } from "@playwright/test";
import { fixture } from "./fixture.mjs";

// A single successful form submission in a fresh local instance per profile.
for (const profile of ["standard", "strict"]) {
  test("release signup " + profile, async ({browser, browserName, page, request}) => {
    test.skip(!process.env.RELEASE_SIGNUP || browserName !== "chromium");
    test.setTimeout(90000);
    const host = await fixture(profile);
    try {
      expect((await request.post(host.url + "/signup")).status()).toBe(412);
      const session = await browser.newBrowserCDPSession();
      async function cpu() {
        const {processInfo} = await session.send("SystemInfo.getProcessInfo");
        return new Map(processInfo.map(p => [p.id, p.cpuTime]));
      }
      await page.setViewportSize({width:390, height:844});
      await page.emulateMedia({colorScheme:"dark"});
      const before = await cpu();
      const challenge = page.waitForResponse("**/protection/v1/challenge");
      const start = performance.now();
      await page.goto(host.url + "/newsletter");
      const {bits, min_age_ms} = await (await challenge).json();
      expect(bits).toBe(profile === "standard" ? 16 : 19);
      expect(min_age_ms).toBe(1500);
      await page.getByLabel("Ihre E-Mail-Adresse").fill("alex@example.org");
      await expect(page.locator('[name="cf-turnstile-response"]')).toHaveValue(/.+/, {timeout:65000});
      const readyMs = Math.round(performance.now() - start);
      const after = await cpu();
      let cpuMs = 0;
      for (const [id, seconds] of after) cpuMs += (seconds - (before.get(id) ?? 0)) * 1000;
      const shots = process.env.SHOTS;
      if (shots) await page.screenshot({path:shots + "/" + profile + "-ready.png"});
      await page.getByRole("button", {name:"Newsletter abonnieren"}).click();
      await expect(page.getByText("Vielen Dank für Ihre Anmeldung.")).toBeVisible();
      if (shots) await page.screenshot({path:shots + "/" + profile + "-success.png"});
      console.log({profile, bits, readyMs, browserCpuMs:Math.round(cpuMs)});
    } finally {
      await host.close();
    }
  });
}
