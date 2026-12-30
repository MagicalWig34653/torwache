import { settle } from "./targets.mjs";

export async function captureAdminView(page, name, chart) {
  const shots = process.env.SHOTS;
  if (!shots) return;
  const devices = { phone: [390, 844], tablet: [820, 1180], desktop: [1280, 900] };
  for (const [device, [width, height]] of Object.entries(devices)) {
    for (const colorScheme of ["light", "dark"]) {
      await page.setViewportSize({ width, height });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await settle(page);
      // Keep the fixed phone navigation below the content in the picture.
      const contentHeight = await page.evaluate(() => document.documentElement.scrollHeight);
      await page.setViewportSize({ width, height: Math.max(height, contentHeight) });
      await page.mouse.move(0, 0);
      if (chart) await chart.press("End");
      await settle(page);
      await page.screenshot({ path: `${shots}/${name}__${device}-${colorScheme}.png`, animations: "disabled" });
    }
  }
}
