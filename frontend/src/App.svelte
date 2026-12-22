<script lang="ts">
  import { api, whenSignedOut } from '$lib/api';
  import { link, route } from '$lib/router.svelte';
  import { session } from '$lib/session.svelte';
  import { Load } from '$lib/load.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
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
  whenSignedOut(() => (session.me = null));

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
  $effect(() => {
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
  <div class="md:flex">
    <nav aria-label="Bereiche" class="side fixed inset-x-0 bottom-0 z-10 border-t border-border pb-[env(safe-area-inset-bottom)] md:sticky md:top-0 md:flex md:h-dvh md:w-60 md:shrink-0 md:flex-col md:border-t-0 md:border-r md:p-3">
      <p class="hidden items-center gap-3 p-2 font-bold md:flex"><img src="/icon.svg" alt="" class="size-8" />Torwache</p>
      <ul class="flex md:mt-3 md:flex-col md:gap-1">
        {#each pages as page}
          <li class="flex-1">
            <a
              href={page.href}
              use:link
              aria-current={here === page.href ? 'page' : undefined}
              class="flex min-h-14 flex-col items-center justify-center gap-1 rounded-lg border border-transparent text-[0.68rem] sm:text-xs md:min-h-11 md:flex-row md:justify-start md:px-3 md:text-base {here === page.href ? 'font-semibold text-link md:border-border md:bg-card md:text-foreground' : 'text-muted-foreground md:text-foreground'}"
            >
              <svg viewBox="0 0 24 24" class="size-5 md:hidden" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d={page.icon} /></svg>
              {page.label}
            </a>
          </li>
        {/each}
      </ul>
      <p class="mt-auto hidden p-2 text-sm text-muted-foreground md:block">Angemeldet als <strong class="text-foreground">{session.me.actor}</strong></p>
    </nav>
    <main class="mx-auto w-full max-w-5xl min-w-0 px-4 pt-6 pb-28 md:px-10 md:pb-10">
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
        <h1 class="mb-2 text-2xl font-bold">Diese Seite gibt es nicht</h1>
        <a href="/" use:link class="text-link underline">Zur Übersicht</a>
      {/if}
    </main>
  </div>
{/if}
