<script lang="ts">
  import { api, whenSignedOut } from '$lib/api';
  import { focusHeading, isDirty, leaving, link, route } from '$lib/router.svelte';
  import { session } from '$lib/session.svelte';
  import { marker, wave } from '$lib/motion';
  import { Load } from '$lib/load.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import { Button } from '$lib/components/ui/button';
  import Skeleton from '$lib/components/Skeleton.svelte';
  import Login from './views/Login.svelte';
  import Setup from './views/Setup.svelte';
  import Overview from './views/Overview.svelte';
  import WayIn from './views/WayIn.svelte';
  import Defaults from './views/Defaults.svelte';
  import IpLists from './views/IpLists.svelte';
  import Access from './views/Access.svelte';
  import Domains from './views/Domains.svelte';

  const check = new Load(async () => {
    try {
      session.me = await api('GET', '/admin/v1/auth/session');
    } catch (e) {
      if ((e as any).status !== 401) throw e;
      session.me = null;
    }
    return true;
  });
  check.reload();
  whenSignedOut(() => {
    session.ended = !!session.me;
    // with something unsaved the page stays as it is, hidden behind the sign-in
    if (!isDirty()) session.me = null;
    else for (const open of document.querySelectorAll('dialog[open]')) (open as HTMLDialogElement).close();
  });

  const pages = [
    { href: '/', label: 'Übersicht', icon: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z' },
    { href: '/defaults', label: 'Standardwerte', icon: 'M4 7h16M4 12h16M4 17h16' },
    { href: '/ip-lists', label: 'IP-Listen', icon: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z' },
    { href: '/domains', label: 'Domains', icon: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c-6 6-6 12 0 18M12 3c6 6 6 12 0 18' },
    { href: '/access', label: 'Zugänge', icon: 'M15 7a4 4 0 1 1-3.5 6L7 17.5V20H4v-3l6.2-6.2A4 4 0 0 1 15 7z' },
  ];
  const way = $derived(route.path.match(/^\/integrations\/([^/]+)$/)?.[1]);
  const here = $derived(way ? '/' : route.path);
  const title = $derived(pages.find((p) => p.href === here)?.label);
  let shownPath = route.path;
  $effect(() => {
    if (route.path === shownPath) return;
    shownPath = route.path;
    wave();
    return focusHeading();
  });
  $effect(() => {
    route.path; // a way in names the tab itself; leaving it must name it again
    document.title = session.me ? `${title ?? 'Nicht gefunden'} · Torwache` : 'Torwache';
  });
</script>

{#if route.path === '/setup'}
  <Setup done={() => check.reload()} />
{:else if check.data === null}
  <main class="mx-auto max-w-3xl p-6">
    {#if check.error}<LoadError message={check.error} retry={() => check.reload()} />{:else}<Skeleton />{/if}
  </main>
{:else if !session.me}
  <Login done={() => check.reload()} />
{:else}
  {#if session.ended}<Login done={() => check.reload()} />{/if}
  <div class="md:flex" hidden={session.ended}>
    <nav aria-label="Bereiche" class="fixed inset-x-0 bottom-0 z-20 border-t-[1.5px] border-border bg-card pb-[env(safe-area-inset-bottom)] md:frame md:sticky md:top-3 md:my-3 md:ml-3 md:flex md:h-[calc(100dvh-1.5rem)] md:w-60 md:shrink-0 md:flex-col md:self-start md:p-[6px]">
      <div class="band hidden md:block"></div>
      <p class="title hidden px-3 pt-4 pb-3 text-2xl md:block">Torwache</p>
      <ul use:marker class="menu relative isolate flex md:flex-col">
        {#each pages as page}
          <li class="flex-1">
            <a
              href={page.href}
              use:link
              aria-current={here === page.href ? 'page' : undefined}
              class="relative flex min-h-[62px] flex-col items-center justify-center gap-1 text-[0.6875rem] transition-colors focus-visible:-outline-offset-3 hover:bg-wash sm:text-xs md:min-h-12 md:flex-row md:justify-start md:px-3.5 md:text-base"
            >
              <svg viewBox="0 0 24 24" class="size-5 md:hidden" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d={page.icon} /></svg>
              {page.label}
            </a>
          </li>
        {/each}
      </ul>
      <p class="mt-auto hidden px-3 py-2 text-sm text-muted-foreground md:block">Angemeldet als <strong class="text-foreground">{session.me.actor}</strong></p>
    </nav>
    <main class="mx-auto w-full max-w-5xl min-w-0 px-4 pt-5 pb-28 md:px-9 md:pt-8 md:pb-12">
      <div class="band -mx-4 -mt-5 mb-5 md:hidden"></div>
      {#key route.path}<div class="page-in">
      {#if way}
        {#key way}<WayIn name={decodeURIComponent(way)} />{/key}
      {:else if route.path === '/'}
        <Overview />
      {:else if route.path === '/defaults'}
        <Defaults />
      {:else if route.path === '/ip-lists'}
        <IpLists />
      {:else if route.path === '/domains'}
        <Domains />
      {:else if route.path === '/access'}
        <Access />
      {:else}
        <h1 class="mb-2">Diese Seite gibt es nicht</h1>
        <a href="/" use:link class="lk text-link">Zur Übersicht</a>
      {/if}
      </div>{/key}
    </main>
  </div>
{/if}

{#if leaving.go}
  <Dialog title="Änderungen verwerfen?" close={() => (leaving.go = null)}>
    <p class="mb-4 text-muted-foreground">Deine Änderungen sind noch nicht gespeichert.</p>
    <div class="flex flex-wrap justify-end gap-2">
      <Button variant="outline" onclick={() => (leaving.go = null)}>Hier bleiben</Button>
      <Button variant="destructive" onclick={() => { const go = leaving.go; leaving.go = null; go?.(); }}>Verwerfen</Button>
    </div>
  </Dialog>
{/if}
