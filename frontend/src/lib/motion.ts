/** The motions of the design language. With reduced motion every end state stands at once. */
import { cubicIn, cubicOut } from 'svelte/easing';

export const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
export const EASE = 'cubic-bezier(0.3, 0.8, 0.3, 1)';
const ms = (duration: number) => (calm() ? 0 : duration);

/** The rest of a list moves up. */
export const move = { duration: () => ms(240) };

/** A new entry is drawn in from the left. */
export const drawIn = (_: Element) => ({ duration: ms(280), easing: cubicOut, css: (t: number) => `clip-path: inset(0 ${(1 - t) * 100}% 0 0)` });
/** A removed entry closes towards the right. */
export const close = (_: Element) => ({ duration: ms(200), easing: cubicIn, css: (t: number) => `clip-path: inset(0 0 0 ${(1 - t) * 100}%)` });
/** The dialog comes from the right and leaves to it. */
export const slideOut = (_: Element) => ({ duration: ms(160), easing: cubicIn, css: (t: number) => `transform: translateX(${(1 - t) * 100}%)` });
/** The save bar rolls up and in again; the content moves with it. */
export function roll(node: HTMLElement, { duration = 220 } = {}) {
  const height = node.offsetHeight;
  const top = parseFloat(getComputedStyle(node).marginTop);
  return {
    duration: ms(duration),
    easing: cubicOut,
    css: (t: number) => `height: ${t * height}px; margin-top: ${t * top}px; min-height: 0; overflow: hidden; padding-block: ${t * 0.875}rem`,
  };
}

/** The mark under the chosen entry travels there: sets --x, --y, --w, --h on the node. */
export function marker(node: HTMLElement) {
  const place = () => {
    const on = node.querySelector<HTMLElement>('[aria-pressed="true"], [aria-current="page"]');
    node.toggleAttribute('data-marked', !!on);
    if (!on) return;
    const [outer, inner] = [node.getBoundingClientRect(), on.getBoundingClientRect()];
    node.style.setProperty('--x', `${inner.x - outer.x}px`);
    node.style.setProperty('--y', `${inner.y - outer.y}px`);
    node.style.setProperty('--w', `${inner.width}px`);
    node.style.setProperty('--h', `${inner.height}px`);
  };
  const watch = new MutationObserver(place);
  watch.observe(node, { subtree: true, attributes: true, attributeFilter: ['aria-pressed', 'aria-current'] });
  const sizes = new ResizeObserver(place);
  sizes.observe(node);
  place();
  return { destroy: () => (watch.disconnect(), sizes.disconnect()) };
}

/** A short tear: the frame breaks for a moment. */
export function tear(node: Element | null | undefined) {
  if (!node || calm()) return;
  node.animate({ transform: ['none', 'translateX(-5px)', 'translateX(4px)', 'translateX(-2px)', 'none'] }, { duration: 320 });
}

const WAVE = 240; // width of one wave of band.svg at its height of 34px
const bands = () => document.querySelectorAll<HTMLElement>('.band');

/** The band moves on by one wave. */
export function wave() {
  if (!calm()) bands().forEach((b) => b.animate({ backgroundPositionX: ['0px', `${WAVE}px`] }, { duration: 500, easing: EASE }));
}

/** The band runs while something is loading and stops on a whole wave. Returns how to stop it. */
export function flow() {
  if (calm()) return () => {};
  const running = Array.from(bands(), (b) => b.animate({ backgroundPositionX: ['0px', `${WAVE}px`] }, { duration: 900, iterations: Infinity }));
  return () =>
    running.forEach((a) => a.effect!.updateTiming({ iterations: (a.effect!.getComputedTiming().currentIteration ?? 0) + 1 }));
}

/** Where the seals stood when a page was left, so that they can travel to their new place. */
const left = new Map<string, { rect: DOMRect; time: number }>();

export function rememberSeals() {
  document.querySelectorAll<HTMLElement>('canvas[data-fly]').forEach((c) => left.set(c.dataset.fly!, { rect: c.getBoundingClientRect(), time: Date.now() }));
}

/** True when the seal travels here from where it stood on the last page. */
export function fly(node: HTMLElement, key: string) {
  const from = left.get(key);
  left.delete(key);
  const to = node.getBoundingClientRect();
  if (!from || calm() || Date.now() - from.time > 3000 || !to.width) return false;
  node.animate(
    { transformOrigin: ['0 0', '0 0'], transform: [`translate(${from.rect.x - to.x}px, ${from.rect.y - to.y}px) scale(${from.rect.width / to.width})`, 'none'] },
    { duration: 320, easing: EASE },
  );
  return true;
}
