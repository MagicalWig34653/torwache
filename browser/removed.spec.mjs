// A person deletes a way in and still finds it in the overview for 13 months, with its statistics and
// changes. SHOTS=<folder> keeps pictures: phone and desktop, light and dark.
import { test, expect } from "@playwright/test";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { passkeys, service, visit } from "./admin-host.mjs";
import { smallTargets } from "./targets.mjs";

test.skip(({ browserName }) => browserName !== "chromium", "virtual passkeys need Chromium");

let host;
test.beforeEach(async () => { host = await service(); });
test.afterEach(async () => { await host.close(); });

const shots = process.env.SHOTS;
async function shot(page, name) {
  if (!shots) return;
  mkdirSync(shots, { recursive: true });
  for (const [device, width, height] of [["desktop", 1280, 900], ["phone", 390, 844]]) {
    await page.setViewportSize({ width, height });
    for (const scheme of ["light", "dark"]) {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await expect(page.getByTestId("loading")).toHaveCount(0);
      expect(await smallTargets(page)).toEqual([]);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
      const full = (await page.locator("dialog[open]").count()) ? height : await page.evaluate(() => document.documentElement.scrollHeight);
      await page.setViewportSize({ width, height: Math.max(height, full) });
      await page.screenshot({ path: `${shots}/${name}__${device}-${scheme}.png`, animations: "disabled" });
      await page.setViewportSize({ width, height });
    }
  }
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ colorScheme: "light" });
}

/** Lets `days` pass: everything written so far moves that far into the past. */
function age(days) {
  const database = new DatabaseSync(join(host.dir, "torwache.db"), { timeout: 5000 });
  for (const table of ["changes", "numbers"]) database.exec(`UPDATE ${table} SET time_ms = time_ms - ${days * 86_400_000}`);
  database.close();
}

test("a deleted way in stays visible as deleted with its numbers and changes, for 13 months", async ({ page, request }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await passkeys(page);
  await page.goto(host.setup);
  await page.getByLabel("Dein Name").fill("Alex Beispiel");
  await page.getByRole("button", { name: "Passkey anlegen" }).click();

  const create = async (title, website) => {
    await page.getByRole("button", { name: "Eingangsweg anlegen" }).click();
    await page.getByLabel("Name", { exact: true }).fill(title);
    await page.getByLabel("Website, auf der das Formular steht").fill(website);
    await page.getByRole("button", { name: "Vorschau ansehen" }).click();
    await page.getByRole("button", { name: "Anlegen", exact: true }).click();
    const secret = (await page.getByTestId("copy-value").first().textContent()).trim();
    const sitekey = (await page.getByTestId("copy-value").nth(1).textContent()).trim();
    await page.getByRole("button", { name: "Ich habe den Schlüssel gespeichert" }).click();
    await expect(page.getByRole("heading", { name: title })).toBeVisible();
    await page.getByRole("link", { name: "Übersicht" }).first().click();
    return { api: host.api, secret, sitekey };
  };
  const contact = await create("Kontaktformular", "www.example.org");
  await create("Gewinnspiel Sommer", "aktion.example.org");
  for (let i = 0; i < 3; i++) await visit(request, contact);
  await request.post(host.api + "/v1/verify", { data: { secret: contact.secret, token: "nonsense", action: "contact" } });

  await page.getByRole("link", { name: "Gewinnspiel Sommer" }).click();
  await page.getByRole("button", { name: "Löschen …" }).click();
  await expect(page.getByRole("dialog")).toContainText("13 Monate");
  await shot(page, "01-delete-question");
  await page.getByRole("button", { name: "Eingangsweg löschen" }).click();

  // the overview lists it as deleted, even though it never had a visitor
  const row = page.getByRole("listitem").filter({ hasText: "Gewinnspiel Sommer" });
  await expect(row).toContainText("Gelöscht");
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await page.getByRole("button", { name: "Löschen …" }).click();
  await page.getByRole("button", { name: "Eingangsweg löschen" }).click();
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
  await expect(page.getByRole("listitem").filter({ hasText: "Kontaktformular" })).toContainText("Gelöscht");
  await shot(page, "02-overview-deleted");

  // its own page: numbers and changes, nothing to set and nothing to do
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  await expect(page.getByRole("heading", { name: "Kontaktformular" })).toBeVisible();
  await expect(page.getByText("Gelöscht am")).toBeVisible();
  await expect(page.getByRole("definition").first()).toHaveText("3");
  await expect(page.getByRole("heading", { name: "Änderungen" })).toBeVisible();
  await expect(page.getByRole("list").last()).toContainText("Gelöscht");
  await expect(page.getByRole("list").last()).toContainText("Angelegt");
  await expect(page.getByRole("switch")).toHaveCount(0);
  await expect(page.locator("main select, main input")).toHaveCount(0);
  await expect(page.locator("main button")).toHaveCount(0);
  await shot(page, "03-deleted-way");
  await page.reload();
  await expect(page.getByText("Gelöscht am")).toBeVisible();

  // over a year later the numbers from before the deletion are still shown
  age(380);
  await page.reload();
  await expect(page.getByRole("heading", { name: "12 Monate bis zur Löschung" })).toBeVisible();
  await expect(page.getByRole("definition").first()).toHaveText("3");
  // the changes are now from another year, so their dates say which
  await expect(page.getByRole("list").last()).toContainText(/\d\d\.\d\d\.\d\d, \d\d:\d\d/);

  age(17);
  await page.reload();
  await expect(page.getByRole("heading", { name: "Diesen Eingangsweg gibt es nicht" })).toBeVisible();
  await page.getByRole("link", { name: "Zur Übersicht" }).click();
  await expect(page.getByRole("heading", { name: "Noch kein Eingangsweg" })).toBeVisible();
  await expect(page.locator("main")).not.toContainText("Kontaktformular");
});
