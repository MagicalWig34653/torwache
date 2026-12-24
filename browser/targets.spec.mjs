// The measuring script itself: measuring must not move what is pictured afterwards.
import { test, expect } from "@playwright/test";
import { smallTargets } from "./targets.mjs";

test("measuring touch areas leaves every scroll position as it was", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const rows = "<p><button style='width:60px;height:60px'>ok</button></p>".repeat(30);
  await page.setContent(`<dialog style="max-height:400px;overflow:auto"><h2>Title</h2>${rows}</dialog>
    <script>document.querySelector("dialog").showModal()</script>`);
  const top = () => page.evaluate(() => document.querySelector("dialog").scrollTop);
  for (const start of [0, 40]) {
    await page.evaluate((y) => (document.querySelector("dialog").scrollTop = y), start);
    await smallTargets(page);
    expect(await top()).toBe(start);
  }
});
