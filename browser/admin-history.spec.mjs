import { expect, test } from "@playwright/test";
import { api, passkeys, service } from "./admin-host.mjs";
import { captureAdminView } from "./admin-evidence.mjs";

test.skip(({ browserName }) => browserName !== "chromium", "virtual passkeys need Chromium");

test("defaults history survives 200 newer integration changes", async ({ page }) => {
  test.setTimeout(90_000);
  const host = await service();
  try {
    await passkeys(page);
    await page.goto(host.setup);
    await page.getByLabel("Dein Name").fill("Alex Beispiel");
    await page.getByRole("button", { name: "Passkey anlegen" }).click();
    await expect(page.getByRole("heading", { name: "Übersicht" })).toBeVisible();

    const path = "/admin/v1/integrations/contact";
    const other = "/admin/v1/integrations/signup";
    await api(page, "PATCH", path, { title: "Kontaktformular", hosts: ["www.example.org"] });
    await api(page, "PATCH", other, { title: "Newsletter", hosts: ["www.example.org"] });
    await api(page, "PATCH", "/admin/v1/defaults", { done_message: "off" });
    for (let revision = 1; revision <= 199; revision++) {
      await api(page, "PATCH", path, { title: `Kontaktformular ${revision}` });
    }
    await api(page, "PATCH", other, { title: "Newsletter-Anmeldung" });

    const general = await api(page, "GET", "/admin/v1/changes?limit=200");
    const specific = await api(page, "GET", "/admin/v1/changes?integration=contact&limit=200");
    expect(general.changes).toHaveLength(200);
    expect(general.changes[0].integration).toBe("signup");
    expect(specific.changes).toHaveLength(200);
    expect(specific.changes.every((change) => change.integration === "contact")).toBe(true);
    expect(specific.changes.slice(0, 199)).toEqual(general.changes.slice(1));
    expect(specific.changes[0].fields).toContainEqual({ path: "title", from: "Kontaktformular 198", to: "Kontaktformular 199" });

    await page.getByRole("link", { name: "Standardwerte" }).click();
    const history = page.getByRole("region", { name: "Änderungen" });
    await expect(history.getByRole("listitem")).toHaveCount(1);
    await expect(history.getByRole("listitem").first()).toContainText("Hinweis nach der Prüfung");
    await expect(history.getByRole("listitem").first()).toContainText("Alex Beispiel");
    await captureAdminView(page, "50-defaults-history");
  } finally {
    await host.close();
  }
});
