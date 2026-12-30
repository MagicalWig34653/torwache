import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { expect, test } from "@playwright/test";
import { api, passkeys, service } from "./admin-host.mjs";
import { captureAdminView } from "./admin-evidence.mjs";

test.skip(({ browserName }) => browserName !== "chromium", "virtual passkeys need Chromium");

// Use the upcoming year boundary so the fixture never ages out of the service's retention.
const year = new Date().getUTCFullYear();
const now = Date.UTC(year + 1, 0, 15, 12);
const removedAt = Date.UTC(year, 11, 15, 12);
const integrationPath = "/admin/v1/integrations/contact";

function seed(host, points, deletion) {
  const db = new DatabaseSync(join(host.dir, "torwache.db"), { timeout: 5000 });
  try {
    db.prepare("UPDATE changes SET time_ms = ? WHERE name = 'contact' AND action = 'create'").run(points[0][0]);
    if (deletion) db.prepare("UPDATE changes SET time_ms = ? WHERE name = 'contact' AND action = 'remove'").run(deletion);
    const count = db.prepare("INSERT INTO numbers VALUES ('day', ?, 'contact', ?, ?)");
    const reject = db.prepare("INSERT INTO rejections VALUES (?, 'contact', 'www.example.org', 'Kontakt', 'check', 'bad_solution', ?)");
    for (const [day, passed, rejected] of points) {
      count.run(day, "ok", passed);
      count.run(day, "bad_solution", rejected);
      count.run(day, "challenge", passed + rejected);
      count.run(day, "solved", passed);
      reject.run(day, rejected);
    }
  } finally {
    db.close();
  }
}

async function checkChart(page, passedTile, rejectedTile, months) {
  const chart = page.getByRole("img", { name: /^Verlauf:/ });
  const passed = months.reduce((sum, [, count]) => sum + count, 0);
  const rejected = months.reduce((sum, [, , count]) => sum + count, 0);
  // The totals in the chart's label are computed from the rendered bars.
  await expect(chart).toHaveAccessibleName(`Verlauf: ${passed} bestanden, ${rejected} abgewiesen`);
  await expect(passedTile).toHaveText(String(passed));
  await expect(rejectedTile).toHaveText(String(rejected));
  const table = page.getByRole("table", { name: "Verlauf je Abschnitt" });
  await expect(table.getByRole("row")).toHaveCount(13);
  for (const [month, accepted, refused] of months) {
    await expect(table.getByRole("row").filter({ hasText: month }).getByRole("cell")).toHaveText([String(accepted), String(refused)]);
  }
}

let host;
test.beforeEach(async ({ page }) => {
  host = await service();
  await passkeys(page);
  await page.goto(host.setup);
  await page.getByLabel("Dein Name").fill("Alex Beispiel");
  await page.getByRole("button", { name: "Passkey anlegen" }).click();
  await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();
  await api(page, "PATCH", integrationPath, { title: "Kontaktformular", hosts: ["www.example.org"] });
  await page.clock.setFixedTime(now);
});
test.afterEach(async () => { await host?.close(); });

test("the overview sums exactly the twelve displayed UTC months", async ({ page }) => {
  seed(host, [
    [Date.UTC(year, 0, 31), 10, 20], // before the first displayed month
    [Date.UTC(year, 1, 1), 2, 1],
    [Date.UTC(year, 11, 31), 3, 2],
    [Date.UTC(year + 1, 0, 1), 5, 3],
    [Date.UTC(year + 1, 0, 15), 7, 4], // current partial month
    [Date.UTC(year + 1, 0, 16), 30, 40], // after the selected end
  ]);
  await page.reload();
  await page.getByRole("button", { name: "12 Monate" }).click();
  await checkChart(page, page.getByTestId("tile-Prüfungen bestanden"), page.getByTestId("tile-Abgewiesen"), [
    [`Februar ${year}`, 2, 1],
    [`Dezember ${year}`, 3, 2],
    [`Januar ${year + 1}`, 12, 7],
  ]);
  await captureAdminView(page, "51-overview-twelve-months", page.getByRole("slider", { name: /Verlauf/ }));
});

test("a deleted integration uses its deletion time for totals, bars and rejection details", async ({ page }) => {
  await api(page, "DELETE", integrationPath);
  seed(host, [
    [Date.UTC(year - 1, 11, 31), 10, 20], // before the first displayed month
    [Date.UTC(year, 0, 1), 2, 1],
    [Date.UTC(year, 10, 30), 3, 2],
    [Date.UTC(year, 11, 1), 5, 3],
    [Date.UTC(year, 11, 15), 7, 4], // deletion day
    [Date.UTC(year, 11, 16), 30, 40], // after deletion, before the browser clock
  ], removedAt);
  await page.reload();
  await page.getByRole("link", { name: "Kontaktformular" }).click();
  const figures = page.getByTestId("way-figures").locator("dd.figure");
  await checkChart(page, figures.nth(0), figures.nth(1), [
    [`Januar ${year}`, 2, 1],
    [`November ${year}`, 3, 2],
    [`Dezember ${year}`, 12, 7],
  ]);
  const details = page.getByRole("region", { name: "Woher die Abweisungen kommen" });
  await expect(details.getByRole("listitem")).toHaveCount(1);
  await expect(details.getByRole("listitem").first()).toContainText("10 mal");
  await expect(details.getByRole("listitem").first()).toContainText(`zuletzt am 15.12.${year}`);
  await captureAdminView(page, "52-deleted-way-twelve-months", page.getByRole("slider", { name: /Verlauf/ }));
});
