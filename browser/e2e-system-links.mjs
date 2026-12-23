import { test as base, expect } from "@playwright/test";

// Playwright's test with mailto:, tel: and sms: links held inside the browser: a click or window.open is recorded in
// `systemLinks` instead of starting the mail or phone program of this machine, and fails the test unless it emptied the
// list itself. All specs import `test` from here.
export const test = base.extend({
  systemLinks: [async ({context}, use) => {
    const links = [];
    await context.exposeBinding("__systemLink", (_source, url) => { links.push(url); });
    await context.addInitScript(() => {
      const outside = url => /^(mailto|tel|sms):/i.test(url);
      const hold = url => window.__systemLink(url);
      document.addEventListener("click", event => {
        const link = event.target.closest?.("a[href]");
        if (link && outside(link.getAttribute("href"))) { event.preventDefault(); hold(link.getAttribute("href")); }
      }, true);
      const open = window.open.bind(window);
      window.open = (url, ...rest) => (outside(String(url)) ? (hold(String(url)), null) : open(url, ...rest));
    });
    await use(links);
    expect(links, "the test opened a link that would start a program of this machine").toEqual([]);
  }, {auto: true}],
});
export { expect };
