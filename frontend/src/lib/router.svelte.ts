import { rememberSeals } from './motion';

export const route = $state({ path: location.pathname, query: location.search });

const unsaved = new Set<() => boolean>();
/** Set while the page asks whether the unsaved changes may go; `go` leaves. */
export const leaving = $state<{ go: (() => void) | null }>({ go: null });
export const isDirty = () => [...unsaved].some((dirty) => dirty());

/** Asks before the page is left while there is something unsaved. Returns how to stop asking. */
export function guardLeaving(dirty: () => boolean) {
  const ask = () => dirty();
  unsaved.add(ask);
  const unload = (e: BeforeUnloadEvent) => ask() && e.preventDefault();
  addEventListener('beforeunload', unload);
  return () => {
    removeEventListener('beforeunload', unload);
    unsaved.delete(ask);
  };
}

let held = 0;
/** While something is shown only once, neither "back" nor a reload takes it away. Returns how to let go. */
export function holdPage() {
  const unload = (e: BeforeUnloadEvent) => e.preventDefault();
  held++;
  addEventListener('beforeunload', unload);
  return () => {
    held--;
    removeEventListener('beforeunload', unload);
  };
}

export function go(to: string, replace = false) {
  if (!replace && isDirty()) leaving.go = () => move(to, false);
  else move(to, replace);
}

function move(to: string, replace: boolean) {
  rememberSeals();
  history[replace ? 'replaceState' : 'pushState']({}, '', to);
  route.path = location.pathname;
  route.query = location.search;
  window.scrollTo(0, 0);
}

addEventListener('popstate', () => {
  if (held) {
    history.pushState({}, '', route.path + route.query);
    return;
  }
  if (isDirty()) {
    const to = location.pathname + location.search;
    history.pushState({}, '', route.path + route.query);
    leaving.go = () => move(to, false);
    return;
  }
  rememberSeals();
  route.path = location.pathname;
  route.query = location.search;
});

/**
 * After a change of page the focus goes to its heading, so a screen reader says where one is.
 * The heading may still be loading. Returns how to stop waiting.
 */
export function focusHeading() {
  const before = document.activeElement;
  const found = () => {
    // whoever has moved on meanwhile is left where they are
    const now = document.activeElement;
    if (now !== before && now !== document.body && !now?.closest('dialog')) return true;
    const heading = document.querySelector<HTMLElement>('main h1');
    if (!heading) return false;
    heading.tabIndex = -1;
    heading.focus({ preventScroll: true });
    // a dialog that is still leaving keeps the focus to itself
    return document.activeElement === heading;
  };
  if (found()) return;
  const waiting = new MutationObserver(() => found() && waiting.disconnect());
  waiting.observe(document.body, { childList: true, subtree: true });
  return () => waiting.disconnect();
}

/** A link that stays on the page. */
export function link(node: HTMLAnchorElement) {
  const click = (e: MouseEvent) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
    e.preventDefault();
    go(node.getAttribute('href')!);
  };
  node.addEventListener('click', click);
  return { destroy: () => node.removeEventListener('click', click) };
}
