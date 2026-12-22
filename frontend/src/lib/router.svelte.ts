export const route = $state({ path: location.pathname, query: location.search });

export function go(to: string, replace = false) {
  history[replace ? 'replaceState' : 'pushState']({}, '', to);
  route.path = location.pathname;
  route.query = location.search;
  window.scrollTo(0, 0);
}

addEventListener('popstate', () => {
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
