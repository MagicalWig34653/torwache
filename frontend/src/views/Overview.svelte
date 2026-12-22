<script lang="ts">
  import { api } from '$lib/api';
  import { number, slug, hostOf } from '$lib/format';
  import { Load } from '$lib/load.svelte';
  import { go, link } from '$lib/router.svelte';
  import { session } from '$lib/session.svelte';
  import { bars, raisedOf, ranges, statsPath, totals } from '$lib/stats';
  import { checks } from '$lib/settings';
  import { Button } from '$lib/components/ui/button';
  import { Input } from '$lib/components/ui/input';
  import { Label } from '$lib/components/ui/label';
  import Badge from '$lib/components/Badge.svelte';
  import Card from '$lib/components/Card.svelte';
  import Chart from '$lib/components/Chart.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import Secret from '$lib/components/Secret.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';

  let range = $state.raw(ranges[1]);
  const load = new Load(async () => {
    const [ways, stats, lists, domains] = await Promise.all(
      ['/admin/v1/integrations', statsPath(range), '/admin/v1/ip-lists', '/admin/v1/domains'].map((path) => api('GET', path)),
    );
    const blocked = domains.domains.length > 0 && !domains.domains.some((d: any) => d.active);
    return { ways: ways.integrations as any[], stats, range, blocked, ownHost: domains.server.public_host as string | null, listsBehind: (lists.ip_lists as any[]).some((l) => l.state !== 'ok') };
  });
  $effect(() => {
    range;
    load.reload();
  });

  const counted = $derived(load.data ? Object.values<any>(load.data.stats.integrations) : []);
  const sum = $derived(totals(counted));
  const percent = (part = 0, all = 0) => (all ? Math.round((part / all) * 100) : 0);
  const rows = $derived.by(() => {
    if (!load.data) return [];
    const known = load.data.ways.map((w) => ({ ...w, removed: false }));
    const gone = Object.entries<any>(load.data.stats.integrations)
      .filter(([, i]) => i.removed)
      .map(([name]) => ({ name, title: name, removed: true, state: 'removed', values: null }));
    return [...known, ...gone].map((w) => ({
      ...w,
      // no address the forms use is answered any more
      state: load.data!.blocked && !load.data!.ownHost && !w.removed ? 'unreachable' : w.state,
      passed: load.data!.stats.integrations[w.name]?.passed ?? 0,
      rejected: load.data!.stats.integrations[w.name]?.rejected ?? 0,
    }));
  });
  const surging = $derived(
    (load.data?.ways ?? []).flatMap((w) => {
      const surge = load.data!.stats.integrations[w.name]?.surge;
      return surge ? [{ name: w.name as string, title: w.title as string, challenges: surge.challenges as number, usual: surge.usual as number }] : [];
    }),
  );
  const reasons = $derived(
    load.data
      ? Object.entries<any>(load.data.stats.names)
          .filter(([code, n]) => n.kind === 'rejected' && sum[code])
          .map(([code, n]) => ({ text: n.text_de as string, count: sum[code] }))
          .sort((a, b) => b.count - a.count)
      : [],
  );

  // a new way in: form, preview, saved with the secret
  let creating = $state<'form' | 'preview' | null>(null);
  let title = $state('');
  let host = $state('');
  let preview = $state<any>(null);
  let failed = $state('');
  let busy = $state(false);
  let made = $state<{ secret: string; sitekey: string; name: string } | null>(null);
  const name = $derived(slug(title, rows.map((r) => r.name)));
  const body = () => ({ title: title.trim(), hosts: [hostOf(host)] });

  function open() {
    title = host = failed = '';
    creating = 'form';
  }

  async function step(run: () => Promise<void>) {
    busy = true;
    failed = '';
    try {
      await run();
    } catch (e) {
      failed = (e as Error).message;
    }
    busy = false;
  }

  const show = (e: SubmitEvent) => {
    e.preventDefault();
    step(async () => {
      preview = (await api('PATCH', `/admin/v1/integrations/${name}?dry_run=true`, body())).integration;
      creating = 'preview';
    });
  };

  const save = () =>
    step(async () => {
      const answer = await api('PATCH', `/admin/v1/integrations/${name}`, body());
      creating = null;
      load.reload(); // the list behind the key already shows the new way in
      made = { secret: answer.secret, sitekey: answer.integration.sitekey, name };
    });
</script>

<div class="mb-5 flex flex-wrap items-end justify-between gap-3">
  <div>
    <h1 class="text-2xl font-bold">Übersicht</h1>
    <p class="max-w-2xl text-muted-foreground">Alle Eingangswege, {range.since}. Ein Eingangsweg ist eine Stelle, an der Besucher etwas abschicken.</p>
  </div>
  {#if rows.length}
    <div role="group" aria-label="Zeitraum" class="flex rounded-lg border border-border bg-muted p-1">
      {#each ranges as r}
        <button type="button" aria-pressed={range === r} onclick={() => (range = r)} class="min-h-9 rounded-md px-3 text-sm {range === r ? 'border border-border bg-card font-semibold' : 'text-muted-foreground'}">{r.label}</button>
      {/each}
    </div>
  {/if}
</div>

{#if load.error}
  <div class="mb-4"><LoadError message={load.error} retry={() => load.reload()} /></div>
{/if}

{#if load.data?.listsBehind}
  <p class="mb-4 rounded-lg border border-border bg-warning-bg p-3 text-warning">
    <strong>Nicht alle IP-Listen sind aktuell.</strong> Der Schutz läuft weiter, nur ohne den neuen Stand.
    <a href="/ip-lists" use:link class="ml-1 font-semibold underline">Zu den IP-Listen</a>
  </p>
{/if}

{#if load.data?.blocked}
  <p class="mb-4 rounded-lg border border-destructive p-3 text-destructive">
    <strong>Keine eingetragene Domain ist aktiv.</strong>
    {load.data.ownHost ? `Formulare bekommen die Prüfung nur noch unter ${load.data.ownHost}.` : 'Formulare bekommen die Prüfung gerade nicht.'}
    <a href="/domains" use:link class="ml-1 font-semibold underline">Zu den Domains</a>
  </p>
{/if}

{#each surging as s (s.name)}
  <p class="mb-4 rounded-lg border border-border bg-warning-bg p-3 text-warning">
    <strong>Ungewöhnlich viel Verkehr bei „{s.title}“: {number(s.challenges)} Aufgaben in einer Stunde, sonst höchstens {number(s.usual)}.</strong>
    Es wird niemand deshalb abgewiesen.
    <a href="/integrations/{s.name}" use:link class="ml-1 font-semibold underline">Zum Eingangsweg</a>
  </p>
{/each}

{#if !load.data}
  {#if !load.error}<Skeleton overview />{/if}
{:else if rows.length === 0}
  <Card>
    <div class="py-6 text-center">
      <h2 class="mb-1 text-lg font-semibold">Noch kein Eingangsweg</h2>
      <p class="mx-auto mb-4 max-w-md text-muted-foreground">Lege für jedes Formular, das geschützt werden soll, einen Eingangsweg an. Danach siehst du hier, wie viele Besucher durchgekommen sind.</p>
      <Button onclick={open}>Eingangsweg anlegen</Button>
    </div>
  </Card>
{:else}
  <div class="grid gap-4">
    <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
      {#each [
        ['Aufgaben ausgegeben', sum.challenge ?? 0, `davon gelöst ${percent(sum.solved, sum.challenge)} %`],
        ['Prüfungen bestanden', sum.passed ?? 0, `${percent(sum.passed, (sum.passed ?? 0) + (sum.rejected ?? 0))} % aller Einsendungen`],
        ['Abgewiesen', sum.rejected ?? 0, reasons[0] ? `meist: ${reasons[0].text}` : 'niemand'],
        ['Erschwert', raisedOf(sum), `davon Tor-Netz: ${number(sum.tor_raised ?? 0)}`],
      ] as [label, value, note]}
        <div class="rounded-xl border border-border bg-card p-4">
          <p class="text-sm text-muted-foreground">{label}</p>
          <p class="text-2xl font-bold" data-testid="tile-{label}">{number(value as number)}</p>
          <p class="text-sm text-muted-foreground">{note}</p>
        </div>
      {/each}
    </div>
    <div class="grid gap-4 lg:grid-cols-[3fr_2fr]">
      <Card title="Verlauf"><Chart bars={bars(load.data.range, counted)} /></Card>
      <Card title="Gründe für Abweisungen">
        {#if reasons.length}
          <ul>
            {#each reasons as r}<li class="flex justify-between gap-3 border-b border-border py-1.5 last:border-0"><span>{r.text}</span><strong>{number(r.count)}</strong></li>{/each}
          </ul>
        {:else}
          <p class="text-muted-foreground">In diesem Zeitraum wurde niemand abgewiesen.</p>
        {/if}
        <p class="mt-3 text-sm text-muted-foreground">Gespeichert ohne IP-Adressen und ohne Formularinhalte.</p>
      </Card>
    </div>
    <Card title="Eingangswege">
      {#snippet actions()}<Button onclick={open}>Eingangsweg anlegen</Button>{/snippet}
      <ul>
        <li class="hidden grid-cols-[2fr_2fr_1.5fr_1fr_1fr] gap-3 border-b border-border pb-2 text-sm text-muted-foreground md:grid" aria-hidden="true">
          <span>Name</span><span>Website</span><span>Zustand</span><span class="text-right">Bestanden</span><span class="text-right">Abgewiesen</span>
        </li>
        {#each rows as w (w.name)}
          <li class="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1 border-b border-border py-3 last:border-0 md:grid-cols-[2fr_2fr_1.5fr_1fr_1fr] md:items-center">
            {#if w.removed}
              <span class="font-semibold break-words text-muted-foreground">{w.title}</span>
            {:else}
              <a href="/integrations/{w.name}" use:link class="font-semibold break-words text-link underline">{w.title}</a>
            {/if}
            <span class="order-3 col-span-2 text-sm break-all text-muted-foreground md:order-none md:col-span-1 md:text-base">{w.values?.hosts.value.join(', ') ?? ''}</span>
            <span class="justify-self-end md:justify-self-start"><Badge state={w.state} /></span>
            <span class="order-4 text-sm md:order-none md:text-right md:text-base">{number(w.passed)}<span class="ml-1 md:sr-only">bestanden</span></span>
            <span class="order-5 text-right text-sm md:order-none md:text-base">{number(w.rejected)}<span class="ml-1 md:sr-only">abgewiesen</span></span>
          </li>
        {/each}
      </ul>
    </Card>
  </div>
{/if}

{#if creating}
  <Dialog title={creating === 'form' ? 'Eingangsweg anlegen' : 'Vorschau: Das wird angelegt'} close={() => (creating = null)}>
    {#if creating === 'form'}
      <form class="grid gap-3" onsubmit={show}>
        <p class="text-muted-foreground">Für jede Stelle, an der Besucher etwas abschicken, einen eigenen.</p>
        <div class="grid gap-1">
          <Label for="title">Name</Label>
          <Input id="title" required maxlength={80} placeholder="z. B. Kontaktformular" bind:value={title} />
          <p class="text-sm text-muted-foreground">Nur für dich, z. B. in der Statistik.</p>
        </div>
        <div class="grid gap-1">
          <Label for="host">Website, auf der das Formular steht</Label>
          <Input id="host" required placeholder="www.example.org" bind:value={host} />
        </div>
        {#if failed}<p role="alert" class="text-destructive">{failed}</p>{/if}
        <div class="flex justify-end gap-2">
          <Button variant="outline" onclick={() => (creating = null)}>Abbrechen</Button>
          <Button type="submit" disabled={busy}>Vorschau ansehen</Button>
        </div>
      </form>
    {:else}
      <dl class="mb-4 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
        <dt class="text-muted-foreground">Name</dt><dd class="break-words">{preview.title}</dd>
        <dt class="text-muted-foreground">Website</dt><dd class="break-all">{preview.values.hosts.value.join(', ')}</dd>
        {#each checks as check}
          <dt class="text-muted-foreground">{check.label}</dt>
          <dd>{check.options(preview.values).find((o) => o.id === check.current(preview.values))?.label}</dd>
        {/each}
      </dl>
      <p class="mb-3 text-sm text-muted-foreground">Alle Prüfungen starten mit den Standardwerten; ändern kannst du sie danach. Beim Anlegen entsteht ein geheimer Schlüssel, den du nur einmal siehst.</p>
      {#if failed}<p role="alert" class="mb-3 text-destructive">{failed}</p>{/if}
      <div class="flex justify-end gap-2">
        <Button variant="outline" onclick={() => (creating = 'form')}>Zurück</Button>
        <Button disabled={busy} onclick={save}>Anlegen</Button>
      </div>
    {/if}
  </Dialog>
{/if}

{#if made}
  <Secret
    title="Angelegt: jetzt den Schlüssel sichern"
    secret={made.secret}
    sitekey={made.sitekey}
    publicUrl={session.me?.public_url ?? null}
    close={() => {
      const to = made!.name;
      made = null;
      go(`/integrations/${to}`);
    }}
  />
{/if}
