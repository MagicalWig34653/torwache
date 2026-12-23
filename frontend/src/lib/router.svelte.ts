import { rememberSeals } from './motion';

export const route = $state({ path: location.pathname, query: location.search });

let unsaved: (() => boolean) | null = null;
const stay = () => !confirm('Deine Änderungen sind noch nicht gespeichert. Seite trotzdem verlassen?');

/** Asks before the page is left while there is something unsaved. Returns how to stop asking. */
export function guardLeaving(dirty: () => boolean) {
  const ask = () => dirty();
  unsaved = ask;
  const unload = (e: BeforeUnloadEvent) => ask() && e.preventDefault();
  addEventListener('beforeunload', unload);
  return () => {
    removeEventListener('beforeunload', unload);
    if (unsaved === ask) unsaved = null;
  };
}

export function go(to: string, replace = false) {
  if (!replace && unsaved?.() && stay()) return;
  rememberSeals();
  history[replace ? 'replaceState' : 'pushState']({}, '', to);
  route.path = location.pathname;
  route.query = location.search;
  window.scrollTo(0, 0);
}

addEventListener('popstate', () => {
  if (unsaved?.() && stay()) return history.pushState({}, '', route.path + route.query);
  rememberSeals();
  route.path = location.pathname;
  route.query = location.search;
});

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
