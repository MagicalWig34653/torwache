// Pictures of every management view on phone, tablet and desktop, light and dark, empty, full,
// loading and failing. Test data only. Runs only with SHOTS=<folder>, see .github/workflows/screenshots.yml.
import { test, expect } from "@playwright/test";
import { mkdirSync, writeFileSync } from "node:fs";
import { api, passkeys, service, visit } from "./admin-host.mjs";
import { settle, smallTargets } from "./targets.mjs";

const shots = process.env.SHOTS;
test.skip(!shots, "set SHOTS to take the pictures");
test.skip(({ browserName }) => browserName !== "chromium", "virtual passkeys need Chromium");
test.describe.configure({ timeout: 600_000 });

const devices = { phone: [390, 844], tablet: [820, 1180], desktop: [1280, 900], landscape: [844, 390], zoom200: [640, 450] };
const report = {};
let host;
test.beforeAll(() => mkdirSync(shots ?? ".", { recursive: true }));
test.beforeEach(async () => { host = await service(); });
test.afterEach(async ({}, info) => {
  await host.close();
  writeFileSync(`${shots}/report-${info.title.replace(/\W+/g, "-")}.json`, JSON.stringify(report, null, 1));
});

async function shot(page, name, { loading = false } = {}) {
  for (const [device, [width, height]] of Object.entries(devices)) {
    await page.setViewportSize({ width, height });
    if (!loading) await expect(page.getByTestId("loading")).toHaveCount(0);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    report[`${name} ${device}`] = { overflow: Math.max(0, overflow), small: loading ? [] : await smallTargets(page) };
    // what a screen reader is given, in reading order
    if (device === "phone") writeFileSync(`${shots}/${name}.aria.txt`, await page.locator("body").ariaSnapshot());
    // full pictures stretch the window, so what a short screen really shows needs its own picture
    if (height <= 500 && await bar(page).count()) {
      await settle(page);
      await page.screenshot({ path: `${shots}/${name}__${device}-screen.png`, animations: "disabled" });
    }
    for (const scheme of ["light", "dark"]) {
      await page.emulateMedia({ colorScheme: scheme });
      // a dialog stays in view; a page is shown in full, with the fixed menu at its end
      if (!(await page.locator("dialog[open]").count())) {
        const full = await page.evaluate(() => document.documentElement.scrollHeight);
        await page.setViewportSize({ width, height: Math.max(height, full) });
      }
      await settle(page);
      await page.screenshot({ path: `${shots}/${name}__${device}-${scheme}.png`, animations: "disabled" });
      await page.setViewportSize({ width, height });
    }
  }
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ colorScheme: "light" });
}

async function setUp(page, takeShot = false) {
  await page.setViewportSize({ width: 1280, height: 900 });
  await passkeys(page);
  await page.goto(host.setup);
  await page.getByLabel("Dein Name").fill("Alex Beispiel");
  if (takeShot) await shot(page, "00-setup");
  await page.getByRole("button", { name: "Passkey anlegen" }).click();
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
}

const nav = (page, name) => page.getByRole("navigation").getByRole("link", { name }).click();
const cancel = (page) => page.getByRole("dialog").getByRole("button", { name: /Abbrechen|Schließen|Fertig/ }).click();
const bar = (page) => page.getByRole("region", { name: "Ungespeicherte Änderungen" });

test("empty", async ({ page }) => {
  await setUp(page, true);
  await shot(page, "01-overview-empty");
  await nav(page, "Standardwerte");
  await shot(page, "02-defaults-empty");
  await nav(page, "IP-Listen");
  await shot(page, "03-ip-lists-empty");
  await nav(page, "Domains");
  await shot(page, "04-domains-empty");
  await nav(page, "Zugänge");
  await shot(page, "05-access-first");
  await page.goto(host.page + "/integrations/nope");
  await shot(page, "06-way-missing");
  await page.goto(host.page + "/nope");
  await shot(page, "07-page-missing");
});

test("filled", async ({ page, request }) => {
  await setUp(page);
  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  await shot(page, "10-create-form");
  await page.getByLabel("Name", { exact: true }).fill("Kontaktformular");
  await page.getByLabel("Website, auf der das Formular steht").fill("www.example.org");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  await expect(page.getByRole("dialog")).toContainText("Mindestzeit bis zum Abschicken");
  await shot(page, "11-create-preview");
  await page.getByRole("button", { name: "Anlegen", exact: true }).click();
  await expect(page.getByRole("dialog")).toContainText("nur jetzt");
  const secret = (await page.getByTestId("copy-value").first().textContent()).trim();
  const sitekey = (await page.getByTestId("copy-value").nth(1).textContent()).trim();
  await shot(page, "12-create-key");
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();
  for (const [name, title] of [["newsletter", "Newsletter-Anmeldung im Fußbereich"], ["warranty", "Gewährleistungsanfrage"]]) {
    await api(page, "PATCH", `/admin/v1/integrations/${name}`, { title, hosts: ["www.example.org", "shop.example.org"] });
  }
  await api(page, "PATCH", "/admin/v1/integrations/warranty", { active: "off" });
  for (let i = 0; i < 3; i++) await visit(request, { api: host.api, sitekey, secret });
  await visit(request, { api: host.api, sitekey, secret, wait: false });
  await request.post(host.api + "/v1/verify", { data: { secret, token: "nonsense", action: "contact" } });
  // a copy of the form on another website
  await request.post(host.api + "/v1/challenge", { headers: { Origin: "https://kopie-des-formulars.example.net" },
    data: { sitekey, action: "contact", form: "footer" } });

  await nav(page, "Übersicht");
  await expect(page.getByRole("link", { name: "Gewährleistungsanfrage" })).toBeVisible();
  await shot(page, "13-overview");
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await shot(page, "14-way");
  await page.getByLabel("Rechenaufwand", { exact: true }).selectOption({ label: "Hoch (einige Sekunden)" });
  await expect(bar(page)).toContainText("Hoch");
  await shot(page, "15-way-unsaved");
  await bar(page).getByRole("button", { name: "Verwerfen" }).click();
  await page.getByRole("button", { name: "Website hinzufügen" }).click();
  await shot(page, "16-way-add-website");
  await cancel(page);
  await page.getByRole("button", { name: "Einbau-Anleitung" }).click();
  await shot(page, "17-way-install");
  await cancel(page);
  await page.getByRole("button", { name: "Erneuern …" }).click();
  await shot(page, "18-way-rotate");
  await cancel(page);
  await page.getByRole("button", { name: "Löschen …" }).click();
  await shot(page, "19-way-delete");
  await cancel(page);
  await nav(page, "Übersicht");
  await page.getByRole("link", { name: "Gewährleistungsanfrage" }).click();
  await shot(page, "20-way-off");

  // every warning of the first page at once: a list behind and no active domain
  await page.route("**/admin/v1/ip-lists", (route) => route.fulfill({ json: { ip_lists: [{ name: "tor", state: "failed", age_hours: null, entries: 0, hits: 0 }] } }));
  await page.route("**/admin/v1/domains", (route) => route.fulfill({ json: { notice: "", server: { public_host: null }, domains: [
    { name: "forms.example.org", state: "failed", active: false, status_text: "", problems: [], notes: [], dns_records: [] },
  ] } }));
  await nav(page, "Übersicht");
  await expect(page.getByText("Keine eingetragene Domain ist aktiv")).toBeVisible();
  await shot(page, "20b-overview-warnings");
  await page.unrouteAll({ behavior: "ignoreErrors" });

  await nav(page, "Standardwerte");
  await page.getByLabel("Versuche je Adresse", { exact: true }).selectOption({ label: "Streng" });
  await bar(page).getByRole("button", { name: "Speichern" }).click();
  await expect(bar(page)).toHaveCount(0);
  await page.getByLabel("Adresse oder Netz").fill("198.51.100.0/24");
  await page.getByRole("button", { name: "Hinzufügen" }).click();
  await expect(bar(page)).toContainText("198.51.100.0/24");
  await shot(page, "21-defaults-unsaved");
  await bar(page).getByRole("button", { name: "Verwerfen" }).click();

  await page.route("**/admin/v1/ip-lists", (route) => route.fulfill({ json: { ip_lists: [
    { name: "tor", state: "ok", age_hours: 3, entries: 1240, hits: 18 },
    { name: "spamhaus_drop", state: "stale", age_hours: 72, entries: 1410, hits: 2 },
    { name: "datacenter", state: "failed", age_hours: null, entries: 0, hits: 0 },
  ] } }));
  await nav(page, "IP-Listen");
  await shot(page, "22-ip-lists");
  await page.unroute("**/admin/v1/ip-lists");

  const entry = (name, state, active, status_text, extra = {}) => ({
    name, state, active, status_text, problems: [], notes: [], dns_records: [], checked_ms: Date.now(), ...extra,
  });
  await page.route("**/admin/v1/domains", (route) => route.fulfill({ json: { notice: "", server: { public_host: null }, domains: [
    entry("check.example.org", "active", true, "Die Domain ist erreichbar."),
    entry("forms.example.org", "failed", false, "Der DNS-Eintrag zeigt noch nicht auf diesen Server.", {
      dns_records: [{ type: "A", name: "forms.example.org", value: "192.0.2.10" }, { type: "AAAA", name: "forms.example.org", value: "2001:db8:1234:5678::10" }],
    }),
  ] } }));
  await nav(page, "Domains");
  await expect(page.getByRole("heading", { name: "forms.example.org" })).toBeVisible();
  await shot(page, "23-domains");
  await page.getByRole("button", { name: "Entfernen" }).first().click();
  await shot(page, "24-domain-remove");
  await cancel(page);
  await page.unroute("**/admin/v1/domains");

  await nav(page, "Zugänge");
  await page.getByRole("button", { name: "Person einladen" }).click();
  await shot(page, "25-invite");
  await page.getByLabel("Name der Person").fill("Kim Muster");
  await page.getByRole("button", { name: "Link erstellen" }).click();
  await expect(page.getByTestId("copy-value")).toContainText("/setup?code=");
  await shot(page, "26-invite-link");
  await cancel(page);
  await page.getByRole("button", { name: "Assistent verbinden" }).click();
  await shot(page, "27-assistant");
  await page.getByLabel("Name", { exact: true }).fill("Statistik-Bericht");
  await page.getByRole("button", { name: "Verbinden", exact: true }).click();
  await expect(page.getByTestId("copy-value").nth(1)).toContainText("twa_");
  await shot(page, "28-assistant-key");
  await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();
  await page.getByRole("switch", { name: "Anmeldung mit Benutzername und Passwort" }).click();
  await page.getByRole("button", { name: "Passwort festlegen" }).click();
  await shot(page, "29-password");
  await page.getByLabel("Neues Passwort (mindestens 12 Zeichen)").fill("a long example password");
  await page.getByRole("button", { name: "Speichern" }).click();
  await expect(page.getByRole("status")).toContainText("gespeichert");
  await shot(page, "30-access");
  await page.getByRole("button", { name: "Abmelden" }).click();
  await expect(page.getByRole("button", { name: "Mit Passkey anmelden" })).toBeVisible();
  await shot(page, "31-login");
  await page.getByLabel("Benutzername").fill("Alex Beispiel");
  await page.getByLabel("Passwort", { exact: true }).fill("wrong password here");
  await page.getByRole("button", { name: "Mit Passwort anmelden" }).click();
  await expect(page.getByRole("alert")).toContainText("nicht geklappt");
  await shot(page, "32-login-wrong");
  await page.goto(host.setup);
  await expect(page.getByRole("alert")).toContainText("gilt nicht mehr");
  await shot(page, "33-old-link");
});

test("a deleted way in with no traffic, while loading and after a failed request", async ({ page }) => {
  await setUp(page);
  const integration = "/admin/v1/integrations/contact";
  const url = host.page + "/integrations/contact";
  await api(page, "PATCH", integration, { title: "Kontaktformular", hosts: ["www.example.org"] });
  await api(page, "DELETE", integration);
  await page.goto(url);
  await expect(page.getByText("In diesem Zeitraum ist keine Abweisung aufgeschlüsselt.")).toBeVisible();
  await shot(page, "53-deleted-way-empty");

  const stats = "**/admin/v1/stats?*";
  let release;
  const held = new Promise((done) => (release = done));
  await page.route(stats, async (route) => { await held; await route.continue(); });
  await page.reload();
  await expect(page.getByTestId("loading")).toBeVisible();
  await shot(page, "54-deleted-way-loading", { loading: true });
  release();
  await expect(page.getByText("Gelöscht am")).toBeVisible();
  await page.unroute(stats);

  await page.route(stats, (route) => route.fulfill({ status: 500, json: { error: "disk I/O error" } }));
  await page.reload();
  await expect(page.getByRole("alert")).toBeVisible();
  await shot(page, "55-deleted-way-error");
});

test("loading and failing", async ({ page }) => {
  await setUp(page);
  await api(page, "PATCH", "/admin/v1/integrations/contact", { title: "Kontaktformular", hosts: ["www.example.org"] });
  const views = [
    ["40-overview", "Übersicht", "**/admin/v1/integrations"],
    ["41-defaults", "Standardwerte", "**/admin/v1/defaults"],
    ["42-ip-lists", "IP-Listen", "**/admin/v1/ip-lists"],
    ["43-domains", "Domains", "**/admin/v1/domains"],
    ["44-access", "Zugänge", "**/admin/v1/people"],
  ];
  for (const [file, label, url] of views) {
    let release;
    const held = new Promise((done) => (release = done));
    await page.route(url, async (route) => { await held; await route.continue(); });
    await page.goto(host.page);
    await nav(page, label);
    await expect(page.locator(".skeleton").first()).toBeVisible();
    await shot(page, `${file}-loading`, { loading: true });
    release();
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await page.route(url, (route) => route.fulfill({ status: 500, json: { error: "disk I/O error" } }));
    await page.goto(host.page);
    await nav(page, label);
    await expect(page.getByRole("alert")).toBeVisible();
    await shot(page, `${file}-error`);
    await page.unrouteAll({ behavior: "ignoreErrors" });
  }
  await page.route("**/admin/v1/integrations/contact", (route) => route.fulfill({ status: 500, json: { error: "disk I/O error" } }));
  await page.goto(host.page + "/integrations/contact");
  await expect(page.getByRole("alert")).toBeVisible();
  await shot(page, "45-way-error");
  await page.unrouteAll({ behavior: "ignoreErrors" });

  // who was turned away loads and fails on its own, the rest of the page stays
  const rejections = "**/admin/v1/rejections*";
  let answer;
  const waiting = new Promise((done) => (answer = done));
  await page.route(rejections, async (route) => { await waiting; await route.continue(); });
  await page.goto(host.page + "/integrations/contact");
  await expect(page.locator(".skeleton").first()).toBeVisible();
  await shot(page, "45b-way-rejections-loading", { loading: true });
  answer();
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await page.route(rejections, (route) => route.fulfill({ status: 500, json: { error: "disk I/O error" } }));
  await page.goto(host.page + "/integrations/contact");
  await expect(page.getByRole("alert")).toBeVisible();
  await shot(page, "45c-way-rejections-error");
  await page.unrouteAll({ behavior: "ignoreErrors" });

  // wrong input, answered by the real service
  await page.goto(host.page);
  await nav(page, "Standardwerte");
  await page.getByLabel("Adresse oder Netz").fill("not a network");
  await page.getByRole("button", { name: "Hinzufügen" }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await shot(page, "46-defaults-wrong-input");
  await nav(page, "Übersicht");
  // the typed entry is still in its field, so leaving asks first
  await page.getByRole("dialog").getByRole("button", { name: "Verwerfen" }).click();
  await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Zweites Formular");
  await page.getByLabel("Website, auf der das Formular steht").fill("not a website!");
  await page.getByRole("button", { name: "Vorschau ansehen" }).click();
  await expect(page.getByRole("dialog").getByRole("alert")).toBeVisible();
  await shot(page, "47-create-wrong-input");

  // the connection is gone
  await cancel(page);
  await page.context().setOffline(true);
  await nav(page, "Domains");
  await expect(page.getByRole("alert")).toContainText("Keine Verbindung");
  await shot(page, "48-offline");
  await page.context().setOffline(false);

  // the check before saving gets no answer
  await page.goto(host.page + "/defaults");
  await page.route("**/*dry_run*", (route) => route.abort());
  await page.getByRole("combobox", { name: /Versuche je Adresse/ }).selectOption({ label: "Streng" });
  await expect(page.getByRole("button", { name: "Erneut versuchen" })).toBeVisible();
  await shot(page, "49-check-failed");
  await bar(page).getByRole("button", { name: "Verwerfen" }).click();
  await page.unroute("**/*dry_run*");

  // the chart, read with the arrow keys
  await nav(page, "Übersicht");
  await page.getByRole("slider", { name: /Verlauf/ }).focus();
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByTestId("readout")).toContainText("bestanden");
  await shot(page, "50-chart-keyboard");
});

test("deleted ways", async ({ page, request }) => {
  await setUp(page);
  const create = async (name, title, hosts) => {
    const made = await api(page, "PATCH", `/admin/v1/integrations/${name}`, { title, hosts });
    return { api: host.api, secret: made.secret, sitekey: made.integration.sitekey };
  };
  const long = "Anmeldung zum Sommerfest mit Gewinnspiel und Rückrufbitte für Stammgäste";
  await create("contact", "Kontaktformular", ["www.example.org"]);
  const party = await create("party", long, ["www.example.org"]);
  await create("unused", "Testformular", ["www.example.org"]);
  for (let i = 0; i < 3; i++) await visit(request, party);
  await request.post(host.api + "/v1/verify", { data: { secret: party.secret, token: "nonsense", action: "contact" } });
  // a full history: every kind of value a person may have changed before the deletion
  for (const change of [
    { title: long, hosts: ["www.example.org", "shop.example.org", "veranstaltungen.example.org"] },
    { active: "off" }, { active: "on" }, { done_message: "off" },
  ]) await api(page, "PATCH", "/admin/v1/integrations/party", change);
  await api(page, "DELETE", "/admin/v1/integrations/party");
  await api(page, "DELETE", "/admin/v1/integrations/unused");

  await page.goto(host.page);
  await expect(page.getByRole("listitem").filter({ hasText: "Testformular" })).toContainText("Gelöscht");
  await shot(page, "60-overview-deleted");
  await page.getByRole("link", { name: long }).click();
  await expect(page.getByText("Gelöscht am")).toBeVisible();
  await shot(page, "61-deleted-way");
  await page.goto(host.page + "/integrations/unused");
  await expect(page.getByText("Gelöscht am")).toBeVisible();
  await shot(page, "62-deleted-way-no-visitors");

  const list = "**/admin/v1/integrations";
  let release;
  const held = new Promise((done) => (release = done));
  await page.route(list, async (route) => { await held; await route.continue(); });
  await page.goto(host.page + "/integrations/party");
  await expect(page.locator(".skeleton").first()).toBeVisible();
  await shot(page, "63-deleted-way-loading", { loading: true });
  release();
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await page.route("**/admin/v1/changes*", (route) => route.fulfill({ status: 500, json: { error: "disk I/O error" } }));
  await page.goto(host.page + "/integrations/party");
  await expect(page.getByRole("alert")).toBeVisible();
  await shot(page, "64-deleted-way-error");
  await page.unrouteAll({ behavior: "ignoreErrors" });

  // over a year later: the dates of the changes now name their year
  host.age(380);
  await page.goto(host.page + "/integrations/party");
  await expect(page.getByText("Gelöscht am")).toBeVisible();
  await shot(page, "66-deleted-way-a-year-later");

  // the only thing left is what was deleted
  await api(page, "DELETE", "/admin/v1/integrations/contact");
  await page.goto(host.page);
  await expect(page.getByRole("listitem").filter({ hasText: "Kontaktformular" })).toContainText("Gelöscht");
  await shot(page, "65-overview-only-deleted");
});
