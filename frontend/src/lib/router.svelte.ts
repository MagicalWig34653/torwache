import { rememberSeals } from './motion';

export const route = $state({ path: location.pathname, query: location.search });

let unsaved: (() => boolean) | null = null;
/** Set while the page asks whether the unsaved changes may go; `go` leaves. */
export const leaving = $state<{ go: (() => void) | null }>({ go: null });
export const isDirty = () => !!unsaved?.();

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
