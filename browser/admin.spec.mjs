// The management page in a real browser, with a virtual passkey (Chrome DevTools Protocol).
import { test, expect, chromium } from "@playwright/test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { api, passkeys, service, visit } from "./admin-host.mjs";
import { settle, smallTargets } from "./targets.mjs";

test.skip(({ browserName }) => browserName !== "chromium", "virtual passkeys need Chromium");

let host;
test.beforeEach(async () => { host = await service(); });
test.afterEach(async () => { await host.close(); });

const shots = process.env.SHOTS;
async function shot(page, name) {
  if (!shots) return;
  for (const [width, height] of [[1280, 900], [390, 844]]) {
    await page.setViewportSize({ width, height });
    for (const scheme of ["light", "dark"]) {
      await page.emulateMedia({ colorScheme: scheme });
      await expect(page.getByTestId("loading")).toHaveCount(0);
      // a dialog stays in view; a page is shown in full, with the fixed menu at its end
      if (!(await page.locator("dialog[open]").count())) {
        const full = await page.evaluate(() => document.documentElement.scrollHeight);
        await page.setViewportSize({ width, height: Math.max(height, full) });
      }
      await page.screenshot({ path: `${shots}/${name}-${width}-${scheme}.png`, animations: "disabled" });
      await page.setViewportSize({ width, height });
    }
  }
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ colorScheme: "light" });
}

async function setUp(page) {
  const lose = await passkeys(page);
  await page.goto(host.setup);
  await page.getByLabel("Dein Name").fill("Alex Beispiel");
  await shot(page, "01-setup");
  await page.getByRole("button", { name: "Passkey anlegen" }).click();
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
  return lose;
}

const noHorizontalScroll = async (page) =>
  expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0);

test("sign in, create a way in with a preview, keep its key, see the numbers, change it", async ({ page, request }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await setUp(page);
  await expect(page.getByRole("heading", { name: "Noch kein Eingangsweg" })).toBeVisible();
  await shot(page, "02-empty");

  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Kontaktformular");
  await page.getByLabel("Website, auf der das Formular steht").fill("https://www.example.org/kontakt");
  await shot(page, "03-create");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  const preview = page.getByRole("dialog");
  await expect(preview).toContainText("www.example.org");
  await expect(preview).toContainText("Mindestzeit bis zum Abschicken");
  // the preview keeps nothing
  await expect(page.getByRole("link", { name: "Kontaktformular" })).toHaveCount(0);
  await shot(page, "04-preview");
  await page.getByRole("button", { name: "Anlegen", exact: true }).click();

  await expect(page.getByRole("dialog")).toContainText("nur jetzt");
  const secret = (await page.getByTestId("copy-value").first().textContent()).trim();
  expect(secret).toMatch(/^tws_/);
  const sitekey = (await page.getByTestId("copy-value").nth(1).textContent()).trim();
  // the page that asks for data-form also says where it goes
  await expect(page.getByRole("dialog")).toContainText('data-form="kontakt"');
  const embed = await api(page, "GET", "/admin/v1/integrations/kontaktformular/embed");
  await expect(page.getByTestId("copy-value").nth(2)).toHaveText(embed.html);
  await expect(page.getByRole("dialog")).toContainText("Übernimm die Aktion, die dein Formularserver erwartet.");
  await shot(page, "05-key");
  for (let i = 0; i < 5; i++) await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toContainText("nur jetzt");
  await shot(page, "05b-key-after-esc");
  // the list behind already knows the new way in
  await expect(page.locator('a[href="/integrations/kontaktformular"]')).toHaveCount(1);
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();

  await expect(page.getByRole("heading", { name: "Kontaktformular" })).toBeVisible();
  await expect(page.locator("body")).not.toContainText(secret);

  // one visitor with a wrong token and a real challenge, so that there are numbers
  const origin = "https://www.example.org";
  const challenge = await request.post(host.api + "/v1/challenge", { headers: { Origin: origin }, data: { sitekey, action: "contact" } });
  expect(challenge.status()).toBe(200);
  await request.post(host.api + "/v1/verify", { data: { secret, token: "nonsense", action: "contact" } });
  for (let i = 0; i < 3; i++) expect((await visit(request, { api: host.api, sitekey, secret })).token).toBeTruthy();
  const fast = await visit(request, { api: host.api, sitekey, secret, wait: false });
  expect(fast.token).toBeFalsy();
  await page.reload();
  await expect(page.getByRole("definition").first()).toBeVisible();
  // the numbers say the same everywhere: three through, one without token and one too fast turned away
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  const tile = (name) => page.getByTestId(`tile-${name}`);
  await expect(tile("Prüfungen bestanden")).toHaveText("3");
  await expect(tile("Abgewiesen")).toHaveText("2");
  await shot(page, "08a-statistics");
  await page.getByRole("link", { name: "Kontaktformular" }).click();

  // change with a preview, discard, change again and save
  const effort = page.getByLabel("Rechenaufwand", { exact: true });
  await effort.selectOption({ label: "Hoch (einige Sekunden)" });
  const bar = page.getByRole("region", { name: "Ungespeicherte Änderungen" });
  await expect(bar).toContainText("Rechenaufwand von „Normal (etwa 1 s)“ auf „Hoch (einige Sekunden)“");
  await shot(page, "06-change-preview");
  await bar.getByRole("button", { name: "Verwerfen" }).click();
  await expect(effort).toHaveValue("18");
  await effort.selectOption({ label: "Hoch (einige Sekunden)" });
  // leaving asks first
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  await expect(page.getByRole("dialog")).toContainText("nicht gespeichert");
  await page.getByRole("button", { name: "Hier bleiben" }).click();
  await expect(effort).toHaveValue("20");
  await bar.getByRole("button", { name: "Speichern" }).click();
  await expect(bar).toHaveCount(0);
  await expect(effort).toHaveValue("20");
  await expect(page.getByText("Rechenaufwand von „Standardwert“")).toBeVisible();
  await shot(page, "07-way");
  await noHorizontalScroll(page);

  // a new key, shown once
  await page.getByRole("button", { name: "Erneuern …" }).click();
  await page.getByRole("button", { name: "Schlüssel erneuern" }).click();
  await expect(page.getByRole("dialog")).toContainText("nur jetzt");
  const renewed = (await page.getByTestId("copy-value").first().textContent()).trim();
  expect(renewed).not.toBe(secret);
  await expect(page.getByTestId("copy-value").nth(2)).toHaveText(embed.html);
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();

  await page.getByRole("link", { name: "Übersicht" }).first().click();
  await expect(page.getByRole("link", { name: "Kontaktformular" })).toBeVisible();
  await expect(page.getByText("Aufgaben ausgegeben")).toBeVisible();
  await shot(page, "08-overview");
  // the tears are stamped where they are: the scale of the stamp does not throw them aside
  const shift = await page.locator("path.tears").first().evaluate((tear) => {
    tear.style.animation = "none";
    tear.style.setProperty("transition", "none", "important"); // or the scale is not there yet
    const middle = () => { const box = tear.getBoundingClientRect(); return box.x + box.width / 2; };
    const before = middle();
    tear.style.scale = "1.07";
    const after = middle();
    tear.style.cssText = "";
    return Math.abs(after - before);
  });
  expect(shift).toBeLessThan(2);
  for (const range of ["24 Std.", "30 Tage", "12 Monate"]) {
    await page.getByRole("button", { name: range }).click();
    await expect(page.getByRole("button", { name: range })).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByRole("alert")).toHaveCount(0);
  }
  await page.setViewportSize({ width: 390, height: 844 });
  await noHorizontalScroll(page);
  await page.setViewportSize({ width: 1280, height: 900 });

  // many tries from one address make the check harder, nobody is turned away, and it is counted
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await page.getByLabel("Versuche je Adresse", { exact: true }).selectOption({ label: "Streng" });
  await page.getByRole("region", { name: "Ungespeicherte Änderungen" }).getByRole("button", { name: "Speichern" }).click();
  await expect(page.getByRole("region", { name: "Ungespeicherte Änderungen" })).toHaveCount(0); // saved before the tries arrive
  await expect(page.getByText("Ab 20 Versuchen in 5 Minuten schwerer, ab 64 deutlich schwerer.")).toBeVisible();
  for (let i = 0; i < 70; i++) {
    const again = await request.post(host.api + "/v1/challenge", { headers: { Origin: origin }, data: { sitekey, action: "contact" } });
    expect(again.status()).toBe(200);
  }
  // first what the service counted, so that a failure says which side is wrong
  const counted = () => page.evaluate(async () => (await (await fetch("/admin/v1/stats?resolution=day")).json()).integrations.kontaktformular.totals);
  await expect.poll(counted).toMatchObject({ challenge: 75 + fast.dropped, rate_raised: 44, rate_slowed: 12 + fast.dropped });
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  // tries 20 to 75 of this address, the slowed ones included
  await expect(tile("Erschwert")).toHaveText(String(56 + fast.dropped));

  // a surge needs days of history, so the answer of the real service gets one added
  let hours = 1;
  await page.route("**/admin/v1/stats?**", async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    json.integrations.kontaktformular.surge = { time: Date.now(), hours, challenges: 1840, usual: 120 };
    await route.fulfill({ response, json });
  });
  await page.reload();
  await expect(page.getByText("Ungewöhnlich viel Verkehr bei „Kontaktformular“: 1.840 Aufgaben in einer Stunde, sonst höchstens 120.")).toBeVisible();
  await shot(page, "08b-surge");
  hours = 24;
  await page.reload();
  await expect(page.getByText("Ungewöhnlich viel Verkehr bei „Kontaktformular“: 1.840 Aufgaben in 24 Stunden, sonst etwa 120 am Tag.")).toBeVisible();
  await page.unroute("**/admin/v1/stats?**");

  // delete: the numbers stay, marked
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await page.getByRole("button", { name: "Löschen …" }).click();
  await shot(page, "09-delete");
  await page.getByRole("button", { name: "Eingangsweg löschen" }).click();
  await expect(page.getByText("Gelöscht")).toBeVisible();
});

/** The row with the switch, for the pictures: marked, desktop and phone, light and dark. */
async function rowShot(page, name) {
  if (!shots) return;
  const row = page.locator("li").filter({ has: page.locator("#check-done_message") });
  await row.evaluate((e) => (e.style.outline = "3px solid #e11d48"));
  for (const [width, height] of [[1280, 900], [390, 844]]) {
    await page.setViewportSize({ width, height });
    for (const scheme of ["light", "dark"]) {
      await page.emulateMedia({ colorScheme: scheme });
      await row.evaluate((e) => e.scrollIntoView({ block: "center" }));
      await page.screenshot({ path: `${shots}/${name}-${width}-${scheme}.png`, animations: "disabled" });
    }
  }
  await row.evaluate((e) => (e.style.outline = ""));
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ colorScheme: "light" });
}

test("the installation dialog uses the service's address choices and code", async ({ page }) => {
  await setUp(page);
  await api(page, "PATCH", "/admin/v1/integrations/kontaktformular", {
    title: "Kontaktformular", hosts: ["www.example.org"],
  });
  await page.reload();
  await page.getByRole("link", { name: "Kontaktformular" }).click();

  const first = "formulare.example.org";
  const second = "pruefung.example.org";
  const path = "/admin/v1/integrations/kontaktformular/embed";
  const dialog = page.getByRole("dialog");
  const open = () => page.getByRole("button", { name: "Einbau-Anleitung" }).click();
  const close = () => page.keyboard.press("Escape");
  const showCode = async (domain, base) => {
    const answer = await api(page, "GET", domain ? `${path}?domain=${domain}` : path);
    expect(answer.script_url).toBe(`${base}/turnstile/v0/api.js`);
    await expect(dialog.getByTestId("copy-value").last()).toHaveText(answer.html);
    await expect(dialog).toContainText(`${base}/turnstile/v0/siteverify`);
    await expect(dialog).toContainText('data-form="kontakt" neben data-action');
    await expect(dialog).toContainText('Der neue Code verwendet data-action="default" statt data-action="contact".');
  };

  host.addActiveDomains(first, second);
  await open();
  await expect(dialog).toContainText('data-form="kontakt"');
  const choice = dialog.getByLabel("Adresse für das Formular");
  await expect(dialog.getByTestId("loading")).toHaveCount(0);
  await expect(dialog).toContainText(first);
  await shot(page, "install-two-domains");
  await expect(choice.locator("option")).toHaveText(["Adresse auswählen", first, second]);
  await expect(dialog.getByTestId("copy-value")).toHaveCount(1);
  await choice.selectOption(second);
  await showCode(second, `https://${second}`);
  await shot(page, "install-selected-domain");
  await choice.selectOption(first);
  await showCode(first, `https://${first}`);
  await close();

  await api(page, "DELETE", `/admin/v1/domains/${second}`);
  await open();
  await showCode(null, `https://${first}`);
  await close();

  await api(page, "DELETE", `/admin/v1/domains/${first}`);
  await page.route(`**${path}`, (route) => route.fulfill({ status: 503 }));
  await open();
  await expect(dialog.getByRole("alert")).toContainText("Die Daten konnten nicht geladen werden");
  await expect(dialog.getByTestId("copy-value")).toHaveCount(1);
  await shot(page, "install-load-error");
  await page.unroute(`**${path}`);
  await dialog.getByRole("button", { name: "Erneut versuchen" }).click();
  await showCode(null, "https://check.example.org");
});

test("the done message is switched in the settings, for all forms and for one, and the widget follows", async ({ page, context }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await setUp(page);
  await api(page, "PATCH", "/admin/v1/integrations/kontaktformular", {
    title: "Kontaktformular", hosts: ["www.example.org"],
  });
  const { html } = await api(page, "GET", "/admin/v1/integrations/kontaktformular/embed");

  // a form of the operator, with the real widget of the running service
  await context.route("https://check.example.org/**", async (route) => {
    const url = new URL(route.request().url());
    await route.fulfill({ response: await route.fetch({ url: host.api + url.pathname + url.search }) });
  });
  await context.route("https://www.example.org/kontakt", (route) => route.fulfill({ contentType: "text/html", body:
    `<!doctype html><meta charset="utf-8"><form>${html}</form>` }));
  const form = await context.newPage();
  const hidden = async () => {
    await form.goto("https://www.example.org/kontakt");
    const line = form.locator(".torwache-status");
    await expect(line).toHaveText("Sicherheitsprüfung abgeschlossen.");
    return line.evaluate((e) => e.style.width === "1px" && e.style.position === "absolute");
  };
  const bar = page.getByRole("region", { name: "Ungespeicherte Änderungen" });
  const choice = page.getByLabel("Hinweis nach der Prüfung", { exact: true });
  const save = async () => {
    await bar.getByRole("button", { name: "Speichern" }).click();
    await expect(bar).toHaveCount(0);
  };
  expect(await hidden()).toBe(false);

  // for all forms
  await page.getByRole("navigation").getByRole("link", { name: "Standardwerte" }).click();
  await expect(choice).toHaveValue("on");
  await choice.selectOption({ label: "Aus" });
  await expect(bar).toContainText("Hinweis nach der Prüfung von „Ein“ auf „Aus“");
  await save();
  await expect(choice).toHaveValue("off");
  await rowShot(page, "21-done-defaults");
  expect(await hidden()).toBe(true);

  // one form keeps its own value, and gives it back
  await page.getByRole("navigation").getByRole("link", { name: "Übersicht" }).click();
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await expect(choice).toHaveValue("off");
  await choice.selectOption({ label: "Ein" });
  await save();
  await expect(choice).toHaveValue("on");
  await rowShot(page, "22-done-way");
  expect(await hidden()).toBe(false);
  await page.getByRole("button", { name: "Hinweis nach der Prüfung zurücksetzen" }).click();
  await save();
  await expect(choice).toHaveValue("off");
  expect(await hidden()).toBe(true);

  // and the value for all forms goes back to the built-in one
  await page.getByRole("navigation").getByRole("link", { name: "Standardwerte" }).click();
  const historyBefore = await api(page, "GET", "/admin/v1/changes?integration=");
  const previewPath = "**/admin/v1/defaults?dry_run=true";
  const unavailable = (route) => route.fulfill({ status: 503 });
  await page.route(previewPath, unavailable);
  await page.getByRole("button", { name: "Hinweis nach der Prüfung zurücksetzen" }).click();
  await expect(bar.getByRole("alert")).toBeVisible();
  await expect(choice).toHaveValue("off");
  const hintRow = page.locator("li").filter({ has: choice });
  await expect(hintRow).toContainText("Vorschau nicht verfügbar");
  await rowShot(page, "defaults-reset-preview-error");
  await page.unroute(previewPath, unavailable);
  const dryRun = page.waitForResponse((response) => response.url().endsWith("/admin/v1/defaults?dry_run=true"));
  await bar.getByRole("button", { name: "Erneut versuchen" }).click();
  const preview = await (await dryRun).json();
  await expect(bar).toContainText("Hinweis nach der Prüfung");
  await rowShot(page, "defaults-reset-preview");
  await expect(choice).toHaveValue("on");
  await expect(hintRow).toContainText("Geändert, nicht gespeichert");
  await expect(bar).toContainText("Hinweis nach der Prüfung von „Aus“ auf „Ein“");
  expect(preview.saved).toBe(false);
  expect(preview.values.done_message).toEqual({ value: "on", from: "built_in" });
  expect(preview.values.ip_lists.tor.loaded).toBe(false);
  await expect(page.getByLabel("Tor-Netz", { exact: true })).toHaveValue("off");
  await expect(page.getByText("Diese Liste ist auf dem Server nicht eingerichtet.")).toHaveCount(3);
  expect((await api(page, "GET", "/admin/v1/defaults")).values.done_message.value).toBe("off");
  expect(await api(page, "GET", "/admin/v1/changes?integration=")).toEqual(historyBefore);
  await save();
  await expect(choice).toHaveValue("on");
  expect((await api(page, "GET", "/admin/v1/defaults")).values).toEqual(preview.values);
  expect(await hidden()).toBe(false);
});

test("defaults, IP lists, domains, access, sign out and in again", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await setUp(page);
  const nav = page.getByRole("navigation");

  await nav.getByRole("link", { name: "Standardwerte" }).click();
  await page.getByLabel("Versuche je Adresse", { exact: true }).selectOption({ label: "Streng" });
  await expect(page.getByRole("region", { name: "Ungespeicherte Änderungen" })).toContainText("Streng");
  await page.getByRole("button", { name: "Speichern" }).click();
  await expect(page.getByLabel("Versuche je Adresse", { exact: true })).toHaveValue("strict");
  await expect(page.getByText(/Versuche je Adresse von „Voreinstellung“ auf „Streng“/)).toBeVisible();
  await expect(page.getByRole("option", { name: "1 Sekunde", exact: true })).toHaveCount(1);
  await shot(page, "10-defaults");
  // changed by API or MCP only: the history still names it
  expect(await page.evaluate(async () => (await fetch("/admin/v1/defaults", {
    method: "PATCH", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ done_message: "off" }),
  })).status)).toBe(200);
  await page.reload();
  await expect(page.getByText("Hinweis nach der Prüfung von „Voreinstellung“ auf „Aus“")).toBeVisible();

  await nav.getByRole("link", { name: "IP-Listen" }).click();
  await expect(page.getByRole("heading", { name: "Keine Liste eingerichtet" })).toBeVisible();
  await shot(page, "11-ip-lists");
  // lists with numbers, one of them old (example numbers, the real lists are switched off here)
  await page.route("**/admin/v1/ip-lists", (route) => route.fulfill({ json: { ip_lists: [
    { name: "tor", state: "ok", age_hours: 3, entries: 1240, hits: 18 },
    { name: "spamhaus_drop", state: "stale", age_hours: 72, entries: 1410, hits: 2 },
    { name: "datacenter", state: "ok", age_hours: 5, entries: 5820, hits: 41 },
  ] } }));
  await page.reload();
  // as in the design: one notice above the lists, the figures of each list on its right
  await expect(page.getByText("„Spamhaus-Sperrliste“ ist veraltet (vor 3 Tagen)")).toBeVisible();
  await expect(page.getByTestId("list-tor")).toContainText("Aktuell, Stand vor 3 Std.");
  await expect(page.getByTestId("list-tor")).toContainText("1.240 Einträge, 18 Treffer in 7 Tagen");
  await expect(page.getByTestId("list-tor").locator("p").last()).toHaveCSS("text-align", "right");
  await expect(page.getByRole("button", { name: "Jetzt aktualisieren" }).locator("svg")).not.toHaveCount(0);
  await shot(page, "11b-ip-lists-filled");
  await page.unroute("**/admin/v1/ip-lists");

  await nav.getByRole("link", { name: "Domains" }).click();
  await page.getByLabel("Domain", { exact: true }).fill("pruefung.example.org");
  await page.getByRole("button", { name: "Eintragen" }).click();
  // the first domain changes where forms are served: asked before
  await expect(page.getByRole("dialog")).toContainText("nur noch unter aktiven Domains");
  await shot(page, "12a-domain-ask");
  await page.getByRole("dialog").getByRole("button", { name: "Trotzdem eintragen" }).click();
  await expect(page.getByRole("heading", { name: "pruefung.example.org" })).toBeVisible();
  await expect(page.getByText("kennt seine eigene Adresse noch nicht")).toBeVisible();
  await expect(page.locator("main")).not.toContainText("TORWACHE_");
  await shot(page, "12-domains");
  await page.getByRole("button", { name: "Jetzt prüfen" }).click();
  await expect(page.getByText("Prüfung nicht bestanden")).toBeVisible();
  await expect(page.getByText("lässt sich keine Domain prüfen")).toHaveCount(1);
  await expect(page.locator("main")).not.toContainText("TORWACHE_");
  await shot(page, "12b-domain-checked");
  const way = (method, body) => page.evaluate(async ([method, body]) =>
    (await fetch("/admin/v1/integrations/kontakt", { method, headers: { "Content-Type": "application/json" }, body })).status,
    [method, body && JSON.stringify(body)]);
  expect(await way("PATCH", { title: "Kontaktformular", hosts: ["www.example.org"] })).toBe(200);
  await nav.getByRole("link", { name: "Übersicht" }).click();
  await expect(page.getByText("Keine eingetragene Domain ist aktiv")).toBeVisible();
  await expect(page.getByText("Nicht erreichbar")).toBeVisible();
  await expect(page.getByText("Geschützt")).toHaveCount(0);
  await shot(page, "12c-overview-domain-blocks");
  // the page of the way in says the same
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await expect(page.getByRole("heading", { name: "Kontaktformular" })).toBeVisible();
  await expect(page.getByText("Keine eingetragene Domain ist aktiv")).toBeVisible();
  await expect(page.getByText("Nicht erreichbar")).toBeVisible();
  await expect(page.getByText("Geschützt", { exact: true })).toHaveCount(0);
  await shot(page, "12d-way-domain-blocks");
  expect(await way("DELETE")).toBe(200);
  await nav.getByRole("link", { name: "Domains" }).click();
  await page.getByRole("button", { name: "Entfernen" }).click();
  await page.getByRole("button", { name: "Domain entfernen" }).click();
  await expect(page.getByRole("heading", { name: "pruefung.example.org" })).toHaveCount(0);

  await nav.getByRole("link", { name: "Zugänge" }).click();
  await page.getByRole("button", { name: "Person einladen" }).click();
  await page.getByLabel("Name der Person").fill("Kim Muster");
  await page.getByRole("button", { name: "Link erstellen" }).click();
  await expect(page.getByTestId("copy-value")).toContainText("/setup?code=");
  await shot(page, "13-invite");
  await page.getByRole("button", { name: "Fertig" }).click();
  await page.getByRole("button", { name: "Assistent verbinden" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Statistik-Bericht");
  await page.getByRole("button", { name: "Verbinden", exact: true }).click();
  await expect(page.getByTestId("copy-value").nth(1)).toContainText("twa_");
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();
  await expect(page.getByRole("main").getByRole("heading", { level: 2 }))
    .toContainText(["Personen", "KI-Assistenten", "Anmeldung mit Benutzername und Passwort"]);
  await page.getByRole("switch", { name: "Anmeldung mit Benutzername und Passwort" }).click();
  await page.getByRole("button", { name: "Passwort festlegen" }).click();
  await page.getByLabel("Neues Passwort (mindestens 12 Zeichen)").fill("a long example password");
  await page.getByRole("button", { name: "Speichern" }).click();
  await expect(page.getByRole("status")).toContainText("gespeichert");
  await expect(page.getByText("noch nie benutzt")).toBeVisible();
  await shot(page, "14-access");

  await page.getByRole("button", { name: "Widerrufen" }).click();
  await page.getByRole("button", { name: "Zugriff widerrufen" }).click();
  await expect(page.getByText("Kein Assistent verbunden.")).toBeVisible();

  await page.getByRole("button", { name: "Abmelden" }).click();
  await expect(page.getByRole("button", { name: "Mit Passkey anmelden" })).toBeVisible();
  // nobody is signed in, so the seal does not say "passed"
  await expect(page.locator("canvas.seal")).toHaveAttribute("data-state", "off");
  await shot(page, "15-login");
  await page.getByRole("button", { name: "Mit Passkey anmelden" }).click();
  await expect(page.getByRole("heading", { name: "Zugänge" })).toBeVisible();
  await page.getByRole("button", { name: "Abmelden" }).click();
  await page.getByLabel("Benutzername").fill("Alex Beispiel");
  await page.getByLabel("Passwort", { exact: true }).fill("wrong password here");
  await page.getByRole("button", { name: "Mit Passwort anmelden" }).click();
  await expect(page.getByRole("alert")).toContainText("nicht geklappt");
  await shot(page, "16-login-wrong");
  await page.getByLabel("Passwort", { exact: true }).fill("a long example password");
  await page.getByRole("button", { name: "Mit Passwort anmelden" }).click();
  await expect(page.getByRole("heading", { name: "Zugänge" })).toBeVisible();
});

test("the design language: own fonts, a seal per way in that follows its state, square and filled main action", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await setUp(page);
  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Kontaktformular");
  await page.getByLabel("Website, auf der das Formular steht").fill("www.example.org");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  await page.getByRole("button", { name: "Anlegen", exact: true }).click();
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();

  // the fonts come from the program itself and are really used
  const heading = page.getByRole("heading", { name: "Kontaktformular" });
  await expect(heading).toHaveCSS("font-family", /Bodoni/);
  await expect(page.locator("body")).toHaveCSS("font-family", /Franklin/);
  expect(await page.evaluate(async () => (await Promise.all(['600 20px "Bodoni M"', '500 16px "Franklin"'].map((f) => document.fonts.load(f)))).map((f) => f.length))).toEqual([1, 1]);

  const inked = (canvas) => canvas.evaluate((c) => c.getContext("2d").getImageData(0, 0, c.width, c.height).data.filter((v, i) => i % 4 === 3 && v > 40).length);
  const title = page.locator("canvas[data-state]");
  await expect(title).toHaveAttribute("data-state", "ok");
  await expect.poll(() => inked(title)).toBeGreaterThan(300);

  await page.getByRole("switch", { name: "Schutz aktiv" }).click();
  await page.getByRole("region", { name: "Ungespeicherte Änderungen" }).getByRole("button", { name: "Speichern" }).click();
  await expect(title).toHaveAttribute("data-state", "off");

  await page.getByRole("link", { name: "Übersicht" }).first().click();
  const row = page.getByRole("listitem").filter({ hasText: "Kontaktformular" });
  await expect(row.locator("canvas")).toHaveAttribute("data-state", "off");
  await expect.poll(() => inked(row.locator("canvas"))).toBeGreaterThan(50);
  const main = page.getByRole("button", { name: "Eingangsweg anlegen" });
  await expect(main).toHaveCSS("border-radius", "0px");
  await expect(main).toHaveCSS("background-color", "rgb(23, 61, 53)");
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(15, 38, 32)");
  await page.setViewportSize({ width: 320, height: 700 });
  await noHorizontalScroll(page);
  // the whole row opens the way in, and on a narrow phone its title stays one word
  await row.locator("canvas").click({ force: true });
  await expect(heading).toBeVisible();
  expect((await heading.boundingBox()).height).toBeLessThan(45);
  await noHorizontalScroll(page);
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect(page.getByRole("navigation", { name: "Bereiche" })).toHaveCSS("box-shadow", /inset/);
});

test("loading, a failing server, an old link and a way in that is not there", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await setUp(page);
  // slow answers show placeholders that go away
  let release;
  const held = new Promise((done) => (release = done));
  await page.route("**/admin/v1/integrations", async (route) => { await held; await route.continue(); });
  await page.reload();
  await expect(page.getByTestId("loading")).toBeVisible();
  await expect(page.locator(".skeleton").first()).toBeVisible();
  await expect(page.getByTestId("skeleton-tile")).toHaveCount(4);
  if (shots) {
    await page.screenshot({ path: `${shots}/17-loading-1280-light.png` });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.emulateMedia({ colorScheme: "dark" });
    await page.screenshot({ path: `${shots}/17-loading-390-dark.png` });
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.emulateMedia({ colorScheme: "light" });
  }
  release();
  await expect(page.getByTestId("loading")).toHaveCount(0);
  await page.unroute("**/admin/v1/integrations");

  await page.route("**/admin/v1/integrations", (route) => route.fulfill({ status: 500, json: { error: "disk I/O error" } }));
  await page.reload();
  await expect(page.getByRole("alert")).toContainText("Die Daten konnten nicht geladen werden");
  await expect(page.locator("body")).not.toContainText("disk I/O");
  await shot(page, "18-error");
  await page.unroute("**/admin/v1/integrations");
  await page.getByRole("button", { name: "Erneut versuchen" }).click();
  await expect(page.getByRole("heading", { name: "Noch kein Eingangsweg" })).toBeVisible();

  // a list that did not load is said on the first page, with the way to it
  await page.route("**/admin/v1/ip-lists", (route) => route.fulfill({ json: { ip_lists: [{ name: "tor", state: "failed", age_hours: null, entries: 0, hits: 0 }] } }));
  await page.goto(host.page);
  await expect(page.getByText("Nicht alle IP-Listen sind aktuell")).toBeVisible();
  await shot(page, "18b-lists-failed");
  await page.getByRole("link", { name: "Zu den IP-Listen" }).click();
  await expect(page.getByRole("heading", { name: "IP-Listen" })).toBeVisible();
  await page.unroute("**/admin/v1/ip-lists");

  await page.goto(host.page + "/integrations/nope");
  await expect(page.getByRole("heading", { name: "Diesen Eingangsweg gibt es nicht" })).toBeVisible();

  // no rights: the used link and a visitor without a session
  await page.context().clearCookies();
  await page.goto(host.setup);
  await expect(page.getByRole("alert")).toContainText("gilt nicht mehr");
  await shot(page, "19-old-link");
  await page.goto(host.page + "/access");
  await expect(page.getByRole("button", { name: "Mit Passkey anmelden" })).toBeVisible();
});

test("a lost passkey: the link from the server gives the same person a new one", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  const lose = await setUp(page);
  await lose();
  await page.context().clearCookies();
  await page.goto(host.recoveryLink());
  await expect(page.getByRole("heading", { name: "Neuen Passkey einrichten" })).toBeVisible();
  await expect(page.locator("main")).not.toContainText("ersten Zugang");
  await page.getByLabel("Dein bisheriger Name").fill("Alex Beispiel");
  await shot(page, "20-recovery");
  await page.getByRole("button", { name: "Passkey anlegen" }).click();
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
  await page.getByRole("navigation").getByRole("link", { name: "Zugänge" }).click();
  await expect(page.getByText("2 Passkeys")).toBeVisible();
  await shot(page, "20b-recovered");
});

test("who was turned away: website, form and step, on the page of the way in", async ({ page, request }) => {
  await setUp(page);
  const made = await api(page, "PATCH", "/admin/v1/integrations/contact", { title: "Kontaktformular", hosts: ["www.example.org"] });
  const card = page.getByRole("region", { name: "Woher die Abweisungen kommen" });
  await page.goto(host.page + "/integrations/contact");
  await expect(card).toContainText("keine Abweisung");

  // a copy of the form on another website, and a submission with a made-up answer
  await request.post(host.api + "/v1/challenge", { headers: { Origin: "https://copy.example.net" },
    data: { sitekey: made.integration.sitekey, action: "contact", form: "footer" } });
  await request.post(host.api + "/v1/verify", { data: { secret: made.secret, token: "nonsense", action: "contact" } });
  await page.reload();
  const copy = card.getByRole("listitem").filter({ hasText: "copy.example.net" });
  for (const part of ["Formular „footer“", "während der Prüfung", "von einer nicht eingetragenen Website", "zuletzt am"]) await expect(copy).toContainText(part);
  const unnamed = card.getByRole("listitem").filter({ hasText: "Keine Website genannt" });
  await expect(unnamed).toContainText("beim Abschicken");
  await expect(card.getByRole("listitem")).toHaveCount(2);
  await card.getByRole("button", { name: "12 Monate" }).click();
  await expect(card.getByRole("listitem")).toHaveCount(2);

  // long lists start short
  await page.route("**/admin/v1/rejections*", (route) => route.fulfill({ json: { from: 0, to: 0, names: {}, rows: Array.from({ length: 14 }, (_, i) =>
    ({ integration: "contact", day: 0, hostname: `site-${i}.example.net`, form: "", step: "submit", reason: "used", count: 20 - i })) } }));
  await page.reload();
  await expect(card.getByRole("listitem")).toHaveCount(10);
  await card.getByRole("button", { name: "Alle 14 anzeigen" }).click();
  await expect(card.getByRole("listitem")).toHaveCount(14);

  // its own failure leaves the rest of the page usable
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await page.route("**/admin/v1/rejections*", (route) => route.fulfill({ status: 500, json: { error: "disk I/O error" } }));
  await page.reload();
  await expect(card.getByRole("alert")).toContainText("nicht geladen");
  await expect(page.getByRole("heading", { name: "Einstellungen" })).toBeVisible();
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await card.getByRole("button", { name: "Erneut versuchen" }).click();
  await expect(card.getByRole("listitem")).toHaveCount(2);

  // a deleted way in keeps it
  await api(page, "DELETE", "/admin/v1/integrations/contact");
  await page.reload();
  await expect(card.getByRole("listitem")).toHaveCount(2);
});

test("the browser offers to install the page", async () => {
  // a real profile: a test context counts as a private window, where nothing can be installed
  const profile = mkdtempSync(join(tmpdir(), "profile-"));
  const context = await chromium.launchPersistentContext(profile, { channel: "chromium" });
  try {
    const page = await context.newPage();
    await page.goto(host.page);
    const session = await context.newCDPSession(page);
    const manifest = await session.send("Page.getAppManifest");
    expect(manifest.url).toBe(`${host.page}/manifest.webmanifest`);
    expect(manifest.errors).toEqual([]);
    expect((await session.send("Page.getInstallabilityErrors")).installabilityErrors).toEqual([]);
  } finally {
    await context.close();
    rmSync(profile, { recursive: true, force: true });
  }
});

test("touch: every control is at least 44 px and fields stay usable on phone and tablet", async ({ page }) => {
  await setUp(page);
  await page.evaluate(() => fetch("/admin/v1/integrations/kontaktformular", {
    method: "PATCH", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ title: "Kontaktformular", hosts: ["www.example.org"] }),
  }));
  // one list behind and one domain that is not active: the warnings with their links show
  await page.route("**/admin/v1/ip-lists", (route) => route.fulfill({ json: { ip_lists: [{ name: "tor", state: "failed", age_hours: null, entries: 0, hits: 0 }] } }));
  await page.route("**/admin/v1/domains", (route) => route.fulfill({ json: { notice: "", server: { public_host: null }, domains: [
    { name: "forms.example.org", state: "failed", active: false, status_text: "", problems: [], notes: [], dns_records: [] },
  ] } }));
  await page.goto(host.page);
  await expect(page.getByRole("link", { name: "Zu den Domains" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Zu den IP-Listen" })).toBeVisible();
  for (const [width, height] of [[390, 844], [820, 1180]]) {
    await page.setViewportSize({ width, height });
    for (const path of ["/", "/integrations/kontaktformular", "/defaults", "/integrations/nope", "/nope"]) {
      await page.goto(host.page + path);
      await expect(page.locator("main h1")).toBeVisible();
      await expect(page.getByTestId("loading")).toHaveCount(0);
      expect(await smallTargets(page), `${path} at ${width}`).toEqual([]);
      for (const field of await page.getByLabel("Adresse oder Netz").all()) {
        expect((await field.boundingBox()).width, `network field on ${path} at ${width}`).toBeGreaterThanOrEqual(160);
      }
    }
    await page.goto(host.page + "/access");
    await page.getByRole("button", { name: "Assistent verbinden" }).click();
    expect(await smallTargets(page), `assistant dialog at ${width}`).toEqual([]);
    await page.getByRole("button", { name: "Abbrechen" }).click();
  }
  await page.context().clearCookies();
  await page.goto(host.setup);
  await expect(page.getByRole("alert")).toContainText("gilt nicht mehr");
  expect(await smallTargets(page), "used setup link").toEqual([]);
});

test("hig: the page speaks in the words of its choices, marks wrong input and says why it signs out", async ({ page }) => {
  await setUp(page);
  await page.evaluate(() => fetch("/admin/v1/integrations/kontaktformular", {
    method: "PATCH", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ title: "Kontaktformular", hosts: ["www.example.org"] }),
  }));
  const bar = page.getByRole("region", { name: "Ungespeicherte Änderungen" });
  const nav = page.getByRole("navigation");
  await nav.getByRole("link", { name: "Standardwerte" }).click();
  await page.getByLabel("Versuche je Adresse", { exact: true }).selectOption({ label: "Streng" });
  await bar.getByRole("button", { name: "Speichern" }).click();
  await expect(bar).toHaveCount(0);
  // the history names the choice, not the numbers behind it
  await expect(page.getByText("Versuche je Adresse von „Voreinstellung“ auf „Streng“")).toBeVisible();
  await expect(page.locator("main")).not.toContainText("Versuche bis");
  await page.getByRole("button", { name: "Versuche je Adresse zurücksetzen" }).click();
  await expect(bar).toContainText("Versuche je Adresse");
  await expect(bar).not.toContainText("Herkunft");
  await bar.getByRole("button", { name: "Verwerfen" }).click();

  // wrong input stays in its field, is marked there and never becomes an entry
  const network = page.getByLabel("Adresse oder Netz");
  await network.fill("not a network");
  await page.getByRole("button", { name: "Hinzufügen" }).click();
  await expect(network).toHaveAttribute("aria-invalid", "true");
  await expect(network).toHaveValue("not a network");
  await expect(network).not.toHaveAttribute("data-ok");
  await expect(bar).toHaveCount(0);
  await network.fill("");

  // the browser tab names the way in, and the list again afterwards
  await nav.getByRole("link", { name: "Übersicht" }).click();
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await expect(page).toHaveTitle("Kontaktformular · Torwache");
  await nav.getByRole("link", { name: "Übersicht" }).click();
  await expect(page).toHaveTitle("Übersicht · Torwache");

  // an ended session is explained on the sign-in page
  await page.context().clearCookies();
  await nav.getByRole("link", { name: "Domains" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Du wurdest abgemeldet" })).toBeVisible();
});

test("motion and fit: empty seal before set-up, drawer dialog, equal choices, marks, figures", async ({ page }) => {
  // the other tests run with less motion (playwright.config.mjs); this one wants to see it
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.setViewportSize({ width: 1280, height: 900 });
  await passkeys(page);
  await page.goto(host.setup);
  await expect(page.getByRole("button", { name: "Passkey anlegen" })).toBeVisible();
  // nothing is set up yet, so the seal does not say "passed"
  await expect(page.locator("canvas.seal")).toHaveAttribute("data-state", "off");
  await page.getByLabel("Dein Name").fill("Alex Beispiel");
  await page.getByRole("button", { name: "Passkey anlegen" }).click();

  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  const dialog = page.getByRole("dialog");
  // the dialog comes from the right and takes the whole height
  await expect.poll(async () => dialog.boundingBox().then((b) => [Math.round(b.x + b.width), Math.round(b.height)])).toEqual([1280, 900]);
  await page.getByLabel("Name", { exact: true }).fill("Kontaktformular");
  await page.getByLabel("Website, auf der das Formular steht").fill("www.example.org");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  await page.getByRole("button", { name: "Anlegen", exact: true }).click();
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  // the seal travels from the row to the title and back
  await page.evaluate(() => {
    window.moved = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      if (this.dataset.fly) window.moved.push(String(this.clientWidth));
      return animate.apply(this, args);
    };
  });
  // by the size it arrives in: the row is 48 px, the title 80 px
  const arrived = () => page.evaluate(() => window.moved);
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  await expect.poll(arrived).toContain("48");
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await expect.poll(async () => (await arrived()).at(-1)).toBe("80");

  // as in the design: the figures of the way in stand in three parts under its name
  const figures = page.getByTestId("way-figures");
  await expect(figures.locator("> div")).toHaveCount(3);
  await expect(figures).toContainText("Bestanden");
  await expect(figures).toContainText("in 7 Tagen");
  await expect(figures).not.toHaveCSS("border-top-width", "0px");

  // the figures of the chart can be read without a mouse
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  await page.locator("figure svg rect").last().dispatchEvent("click");
  await expect(page.getByTestId("readout").first()).toContainText("bestanden");

  // the mark under the chosen time range and menu entry has a place to travel to
  const mark = (label) => page.getByRole(label[0], { name: label[1] }).evaluate((e) => parseFloat(e.style.getPropertyValue("--x") || "-1"));
  // the range choice sits to the right of the headline, as in the design
  const headline = await page.getByRole("heading", { level: 1 }).boundingBox();
  const choice = await page.getByRole("group", { name: "Zeitraum" }).boundingBox();
  expect(choice.x).toBeGreaterThan(headline.x + 300);
  expect(choice.y).toBeLessThan(headline.y + headline.height + 40);
  const before = await mark(["group", "Zeitraum"]);
  await page.getByRole("button", { name: "30 Tage" }).click();
  await expect.poll(() => mark(["group", "Zeitraum"])).toBeGreaterThan(before);

  await page.getByRole("link", { name: "Standardwerte" }).click();
  await expect(page.locator("select").first()).toBeVisible();
  const widths = await page.locator("select").evaluateAll((all) => all.map((s) => Math.round(s.getBoundingClientRect().width)));
  expect(new Set(widths).size).toBe(1);

  // a change brings the save bar; saving takes it away again
  await page.locator("#check-min_age").selectOption({ index: 0 });
  const bar = page.getByRole("region", { name: "Ungespeicherte Änderungen" });
  await bar.getByRole("button", { name: "Speichern" }).click();
  await expect(bar).toHaveCount(0);

  // deleting: the question goes, then the seal tears, then the list is back
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await page.getByRole("button", { name: "Löschen …" }).click();
  await page.getByRole("button", { name: "Eingangsweg löschen" }).click();
  await expect(page.locator('canvas.seal[data-state="bad"]')).toBeVisible();
  // and it tears where it is looked at, though the button is far down the page
  await expect(page.locator("canvas.seal")).toBeInViewport({ ratio: 0.9, timeout: 400 });
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();

  // with less motion everything stands at once
  const running = () => page.evaluate(() => document.getAnimations()
    .filter((a) => a.effect.getTiming().duration > 1)
    .map((a) => `${a.animationName ?? a.transitionProperty ?? ""} ${a.effect.target?.className}`));
  await expect.poll(running).toEqual([]); // what the steps before started has ended
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.getByRole("link", { name: "Standardwerte" }).click();
  expect(await running()).toEqual([]);
  await page.getByRole("link", { name: "Übersicht" }).first().click();
  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  expect(await running()).toEqual([]);
  await page.getByRole("button", { name: "Abbrechen" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Eingangsweg anlegen" })).toBeFocused();
});

test("hig: unsaved changes survive an ended session, code is never cut off, wrong websites are marked", async ({ page, context }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await setUp(page);
  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Kontaktformular");
  const website = page.getByLabel("Website, auf der das Formular steht");
  await website.fill("not a website!");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  await expect(website).toHaveAttribute("aria-invalid", "true");
  await expect(website).toHaveAttribute("aria-describedby", "create-error");
  await website.fill("www.example.org");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  await page.getByRole("button", { name: "Anlegen", exact: true }).click();
  await expect(page.getByTestId("copy-value").first()).toBeVisible();
  const cut = await page.getByTestId("copy-value").evaluateAll((all) => all.filter((e) => e.scrollWidth > e.clientWidth).length);
  expect(cut).toBe(0);
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();

  // a wrong website stays in its dialog (saving the key has opened the new way in)
  await page.getByRole("button", { name: "Website hinzufügen" }).click();
  await website.fill("not a website!");
  await page.getByRole("button", { name: "Übernehmen" }).click();
  await expect(website).toHaveAttribute("aria-invalid", "true");
  await page.getByRole("button", { name: "Abbrechen" }).click();
  await expect(page.getByRole("region", { name: "Ungespeicherte Änderungen" })).toHaveCount(0);

  await page.getByRole("navigation").getByRole("link", { name: "Standardwerte" }).click();
  const effort = page.getByLabel("Rechenaufwand", { exact: true });
  await effort.selectOption({ label: "Hoch (einige Sekunden)" });
  const cookies = await context.cookies();
  await context.clearCookies();
  await page.getByRole("button", { name: "Speichern" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Änderungen sind noch da" })).toBeVisible();
  await context.addCookies(cookies);
  await page.getByRole("button", { name: "Mit Passkey anmelden" }).click();
  await expect(effort).toHaveValue("20");
  await page.getByRole("button", { name: "Speichern" }).click();
  await expect(page.getByRole("region", { name: "Ungespeicherte Änderungen" })).toHaveCount(0);
});

test("hig: keyboard reaches every control, nothing overflows when zoomed or in landscape", async ({ page }) => {
  await setUp(page);
  await page.evaluate(() => fetch("/admin/v1/integrations/kontaktformular", {
    method: "PATCH", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ title: "Kontaktformular", hosts: ["www.example.org"] }),
  }));
  for (const path of ["/", "/integrations/kontaktformular", "/defaults", "/ip-lists", "/domains", "/access"]) {
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(host.page + path);
    await expect(page.locator("main h1")).toBeVisible();
    await expect(page.getByTestId("loading")).toHaveCount(0);
    const count = await page.evaluate(() => {
      const all = [...document.querySelectorAll("a[href], button, input, select")].filter((e) => e.getClientRects().length && !e.disabled);
      all.forEach((e) => (e.dataset.tab = "wanted"));
      return all.length;
    });
    const faults = [];
    for (let i = 0; i < count + 5; i++) {
      await page.keyboard.press("Tab");
      const fault = await page.evaluate(() => {
        const e = document.activeElement;
        if (!e?.dataset.tab) return null;
        e.dataset.tab = "reached";
        for (const a of document.getAnimations()) if (Number.isFinite(a.effect.getComputedTiming().endTime)) a.finish();
        const style = getComputedStyle(e);
        const name = e.getAttribute("aria-label") || e.labels?.[0]?.textContent.trim() || e.textContent.trim();
        if (!name) return `no name: ${e.outerHTML.slice(0, 80)}`;
        return style.outlineStyle === "none" && style.boxShadow === "none" ? `no visible focus: ${name}` : null;
      });
      if (fault) faults.push(fault);
    }
    expect(faults, path).toEqual([]);
    expect(await page.locator('[data-tab="wanted"]').evaluateAll((all) => all.map((e) => e.outerHTML.slice(0, 80))), `not reached on ${path}`).toEqual([]);
    // 200 % and 400 % zoom of a 1280 px window, and a phone held sideways
    for (const [width, height] of [[640, 450], [320, 640], [844, 390]]) {
      await page.setViewportSize({ width, height });
      await settle(page);
      const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth
        ? [...document.querySelectorAll("body *")].filter((e) => e.getBoundingClientRect().right > innerWidth + 1)
          .map((e) => `${e.tagName} ${Math.round(e.getBoundingClientRect().width)} ${e.getAttribute("class")?.slice(0, 50)} ${e.textContent.trim().slice(0, 30)}`)
        : []);
      expect(wide, `${path} at ${width}`).toEqual([]);
    }
  }
  // on a short screen the save bar is one row, so it and the bottom menu leave most of the page free
  await page.goto(host.page + "/defaults");
  await page.getByRole("combobox", { name: /Versuche je Adresse/ }).selectOption({ label: "Streng" });
  for (const [width, height] of [[640, 450], [844, 390]]) {
    await page.setViewportSize({ width, height });
    await settle(page);
    const bar = page.getByRole("region", { name: "Ungespeicherte Änderungen" });
    await expect.poll(async () => (await bar.boundingBox()).height, { message: `save bar at ${width}` }).toBeLessThanOrEqual(110);
    expect(await bar.locator("p").evaluateAll((all) => all.filter((p) => p.scrollWidth > p.clientWidth).length), "text cut off").toBe(0);
    expect(await smallTargets(page), `targets at ${width}`).toEqual([]);
  }
});


test("hig: a failed save can be sent again, and going back never takes a key that is shown once", async ({ page }) => {
  await setUp(page);
  // a page to go back to
  await page.getByRole("navigation").getByRole("link", { name: "Standardwerte" }).click();
  await page.getByRole("navigation").getByRole("link", { name: "Übersicht" }).click();
  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Kontaktformular");
  await page.getByLabel("Website, auf der das Formular steht").fill("www.example.org");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  await page.getByRole("button", { name: "Anlegen", exact: true }).click();
  await expect(page.getByRole("dialog")).toContainText("nur jetzt");
  await page.goBack();
  await expect(page.getByRole("dialog")).toContainText("nur jetzt");
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();

  await page.getByRole("navigation").getByRole("link", { name: "Standardwerte" }).click();
  await page.getByRole("combobox", { name: /Versuche je Adresse/ }).selectOption({ label: "Streng" });
  const save = page.getByRole("button", { name: "Speichern" });
  await expect(save).toBeEnabled();
  const lose = (route) => route.request().url().includes("dry_run") ? route.continue() : route.abort();
  await page.route("**/admin/v1/**", lose);
  await save.click();
  const bar = page.getByRole("region", { name: "Ungespeicherte Änderungen" });
  await expect(bar.getByRole("alert")).toBeVisible();
  await expect(bar).toContainText("Versuche je Adresse");
  await expect(save).toBeEnabled();
  await page.unroute("**/admin/v1/**", lose);
  await save.click();
  await expect(bar).toHaveCount(0);
});

test("hig: a new page is announced, the figures of the chart work by keyboard, nothing typed is lost", async ({ page }) => {
  await setUp(page);
  await page.evaluate(() => fetch("/admin/v1/integrations/kontaktformular", {
    method: "PATCH", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ title: "Kontaktformular", hosts: ["www.example.org"] }),
  }));
  const nav = (name) => page.getByRole("navigation").getByRole("link", { name }).click();

  await nav("Standardwerte");
  await expect(page.getByRole("heading", { level: 1, name: "Standardwerte" })).toBeFocused();
  await nav("Übersicht");
  await expect(page.getByRole("heading", { level: 1, name: "Übersicht" })).toBeFocused();

  const chart = page.getByRole("slider", { name: /Verlauf/ });
  await chart.focus();
  const today = await page.getByTestId("readout").textContent();
  expect(today).toContain("bestanden");
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByTestId("readout")).not.toHaveText(today);
  await expect(chart).toHaveAttribute("aria-valuetext", /bestanden/);
  await expect(page.getByRole("table", { name: "Verlauf je Abschnitt" }).getByRole("row")).toHaveCount(8);

  // the check before saving gets no answer: it can be asked again without changing anything
  await nav("Standardwerte");
  const lose = (route) => route.abort();
  await page.route("**/*dry_run*", lose);
  await page.getByRole("combobox", { name: /Versuche je Adresse/ }).selectOption({ label: "Streng" });
  const again = page.getByRole("button", { name: "Erneut versuchen" });
  await expect(again).toBeVisible();
  await page.unroute("**/*dry_run*", lose);
  await again.click();
  await expect(page.getByRole("button", { name: "Speichern" })).toBeEnabled();
  await page.getByRole("button", { name: "Verwerfen" }).click();

  // typed but not added
  await page.getByLabel("Adresse oder Netz").fill("198.51.100.0/24");
  await nav("Übersicht");
  await expect(page.getByRole("dialog")).toContainText("Änderungen verwerfen?");
  await page.getByRole("button", { name: "Verwerfen" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Übersicht" })).toBeFocused();

  await nav("Zugänge");
  await page.getByRole("button", { name: "Person einladen" }).click();
  await page.getByLabel("Name der Person").fill("Alex Beispiel");
  await page.getByRole("button", { name: "Link erstellen" }).click();
  await expect(page.getByLabel("Name der Person")).toHaveAttribute("aria-invalid", "true");
});

test("sign in with a passkey while many other sign-ins are under way", async ({ page, request }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await setUp(page);
  await page.getByRole("link", { name: "Zugänge" }).click();
  await page.getByRole("button", { name: "Abmelden" }).click();
  await expect(page.getByRole("button", { name: "Mit Passkey anmelden" })).toBeVisible();

  // others start to sign in and never finish, before and during the person's own sign-in
  const others = () =>
    Promise.all(Array.from({ length: 50 }, () => request.post(host.page + "/admin/v1/auth/login/options", { data: {} })));
  for (let i = 0; i < 22; i++) await others();
  let going = true;
  let during = 0;
  const flood = (async () => {
    while (going) {
      await others();
      during += 1;
    }
  })();

  await page.getByRole("button", { name: "Mit Passkey anmelden" }).click();
  await expect(page.getByRole("heading", { name: "Zugänge" }).or(page.getByRole("alert"))).toBeVisible();
  going = false;
  await flood;
  expect(during).toBeGreaterThan(0);
  await shot(page, "sign-in-under-load");
  await expect(page.getByRole("heading", { name: "Zugänge" })).toBeVisible();
});
