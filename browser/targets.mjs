/**
 * Controls whose touch area is smaller than 44 x 44 px (Apple HIG). Measured by what a finger hits,
 * so areas enlarged with a pseudo element or a wrapping label count.
 */
export const smallTargets = (page) => page.evaluate(() => {
  // a resize starts short transitions; measure where the page ends up, not where it came from
  for (const animation of document.getAnimations()) {
    if (Number.isFinite(animation.effect.getComputedTiming().endTime)) animation.finish();
  }
  const scope = document.querySelector("dialog[open]") ?? document;
  const controls = new Set([...scope.querySelectorAll("a[href], button, input, select, textarea")]
    .map((e) => (e.matches("[type=radio], [type=checkbox]") && e.closest("label")) || e));
  const small = [];
  // bringing a control into view also scrolls dialogs and lists: all of them go back afterwards
  const scrolled = [...document.querySelectorAll("*")].map((e) => [e, e.scrollLeft, e.scrollTop]);
  const reach = 21;
  for (const control of controls) {
    if (!control.getClientRects().length || control.disabled) continue;
    control.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const box = control.getBoundingClientRect();
    const x = box.left + box.width / 2;
    const y = box.top + box.height / 2;
    const hits = [[x - reach, y], [x + reach, y], [x, y - reach], [x, y + reach]].every(([px, py]) => {
      const found = document.elementFromPoint(px, py);
      return found && (control === found || control.contains(found));
    });
    if (!hits) {
      const name = control.getAttribute("aria-label") || control.textContent.trim() || control.id || control.tagName;
      small.push(`${control.tagName.toLowerCase()} "${name.slice(0, 40)}" ${Math.round(box.width)}x${Math.round(box.height)}`);
    }
  }
  for (const [element, left, top] of scrolled) element.scrollTo({ left, top, behavior: "instant" });
  return small;
});

/** Ends the short transitions a resize or a change of colour scheme starts. */
export const settle = (page) => page.evaluate(async () => {
  const frame = () => new Promise((done) => requestAnimationFrame(done));
  await frame();
  for (const animation of document.getAnimations()) {
    if (Number.isFinite(animation.effect.getComputedTiming().endTime)) animation.finish();
  }
  await frame();
});
