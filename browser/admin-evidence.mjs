import { settle } from "./targets.mjs";

export async function captureAdminView(page, name) {
  const shots = process.env.SHOTS;
  if (!shots) return;
  const devices = { phone: [390, 844], tablet: [820, 1180], desktop: [1280, 900] };
  for (const [device, [width, height]] of Object.entries(devices)) {
    await page.setViewportSize({ width, height });
    for (const colorScheme of ["light", "dark"]) {
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await settle(page);
      await page.screenshot({ path: `${shots}/${name}__${device}-${colorScheme}.png`, fullPage: true, animations: "disabled" });
    }
  }
}
