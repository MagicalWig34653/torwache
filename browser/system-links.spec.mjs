import { test, expect } from "./e2e-system-links.mjs";

// A test run must never hand an address or number to a program of the machine it runs on.
test("a test that opens such a link fails", async ({page, systemLinks}) => {
  test.fail(); // the fixture makes it fail after the test body
  await page.goto("data:text/html," + encodeURIComponent('<a href="mailto:someone@example.org">mail</a>'));
  await page.getByRole("link", {name: "mail"}).click();
  await expect.poll(() => systemLinks.length).toBe(1);
});

test("mailto, tel and sms links stay inside the browser", async ({page, systemLinks}) => {
  const url = "data:text/html," + encodeURIComponent(`<a href="mailto:someone@example.org">mail</a>
    <a href="tel:+10000000">phone</a> <a href="sms:+10000000">text</a>`);
  await page.goto(url);
  for (const name of ["mail", "phone", "text"]) await page.getByRole("link", {name}).click();
  await page.evaluate(() => window.open("mailto:other@example.org"));
  expect(systemLinks).toEqual(["mailto:someone@example.org", "tel:+10000000", "sms:+10000000", "mailto:other@example.org"]);
  expect(page.url()).toBe(url);
  systemLinks.length = 0; // expected here
});
