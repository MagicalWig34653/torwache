<script lang="ts">
  import { api } from '$lib/api';
  import { date, number, slug, hostOf } from '$lib/format';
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
  import Count from '$lib/components/Count.svelte';
  import { close, drawIn, marker, tear, move } from '$lib/motion';
  import { Work } from '$lib/work.svelte';
  import { flip } from 'svelte/animate';
  import Chart from '$lib/components/Chart.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import DomainWarning from '$lib/components/DomainWarning.svelte';
  import { domainBlock } from '$lib/domains';
  import LoadError from '$lib/components/LoadError.svelte';
  import Seal from '$lib/components/Seal.svelte';
  import { sealOf } from '$lib/settings';
  import Secret from '$lib/components/Secret.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';

  let range = $state.raw(ranges[1]);
  const load = new Load(async () => {
    const [ways, stats, lists, domains] = await Promise.all(
      ['/admin/v1/integrations', statsPath(range), '/admin/v1/ip-lists', '/admin/v1/domains'].map((path) => api('GET', path)),
    );
    return { ways: ways.integrations as any[], removed: ways.removed as any[], stats, range, ...domainBlock(domains), listsBehind: (lists.ip_lists as any[]).some((l) => l.state !== 'ok') };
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
    // deleted ones stay listed for 13 months, also without a single visitor in the chosen time
    const gone = load.data.removed.map((w) => ({ ...w, removed: true, values: null }));
    return [...known, ...gone].map((w) => ({
      ...w,
      state: load.data!.unreachable && !w.removed ? 'unreachable' : w.state,
      passed: load.data!.stats.integrations[w.name]?.passed ?? 0,
      rejected: load.data!.stats.integrations[w.name]?.rejected ?? 0,
    }));
  });
  const surging = $derived(
    (load.data?.ways ?? []).flatMap((w) => {
      const surge = load.data!.stats.integrations[w.name]?.surge;
      return surge ? [{ name: w.name as string, title: w.title as string, challenges: surge.challenges as number, usual: surge.usual as number, hours: surge.hours as number }] : [];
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
  // one per button: a tick belongs to what was done
  const previewing = new Work();
  const saving = new Work();
  let made = $state<{ secret: string; sitekey: string; name: string } | null>(null);
  const name = $derived(slug(title, rows.map((r) => r.name)));
  const hostWrong = $derived(/Website/.test(failed));
  const titleWrong = $derived(!hostWrong && /Namen/.test(failed));
  const body = () => ({ title: title.trim(), hosts: [hostOf(host)] });

  function open() {
    title = host = failed = '';
    previewing.reset();
    saving.reset();
    creating = 'form';
  }

  async function step(work: Work, run: () => Promise<void>) {
    busy = true;
    failed = '';
    try {
      await work.run(run);
    } catch (e) {
      failed = (e as Error).message;
      tear(document.querySelector('dialog[open]'));
    }
    busy = false;
  }

  const show = (e: SubmitEvent) => {
    e.preventDefault();
    step(previewing, async () => {
      preview = (await api('PATCH', `/admin/v1/integrations/${name}?dry_run=true`, body())).integration;
      creating = 'preview';
    });
  };

  const save = () =>
    step(saving, async () => {
      const answer = await api('PATCH', `/admin/v1/integrations/${name}`, body());
      creating = null;
      load.reload(); // the list behind the key already shows the new way in
      made = { secret: answer.secret, sitekey: answer.integration.sitekey, name };
    });
</script>

<div class="mb-5 flex flex-wrap items-end justify-between gap-3">
  <div class="min-w-0 flex-1 basis-80">
    <h1>Übersicht</h1>
    <p class="max-w-2xl text-muted-foreground">Alle Eingangswege, {range.since}. Ein Eingangsweg ist eine Stelle, an der Besucher etwas abschicken.</p>
  </div>
  {#if rows.length}
    <div role="group" aria-label="Zeitraum" use:marker class="segmented relative isolate grid w-full auto-cols-auto grid-flow-col shadow-[inset_0_0_0_1.5px_var(--line)] sm:w-auto">
      {#each ranges as r}
        <button type="button" aria-pressed={range === r} onclick={() => (range = r)} class="min-h-11 px-2 text-sm whitespace-nowrap sm:px-3.5 transition-colors duration-200 {range === r ? 'text-primary-foreground' : 'hover:bg-wash'}">{r.label}</button>
      {/each}
    </div>
  {/if}
</div>

{#if load.error}
  <div class="mb-4"><LoadError message={load.error} retry={() => load.reload()} /></div>
{/if}

{#if load.data?.listsBehind}
  <p class="mb-4 border-[1.5px] border-warning px-4 py-3 text-warning">
    <strong>Nicht alle IP-Listen sind aktuell.</strong> Der Schutz läuft weiter, nur ohne den neuen Stand.
    <a href="/ip-lists" use:link class="lk ml-1">Zu den IP-Listen</a>
  </p>
{/if}

{#if load.data?.blocked}<DomainWarning ownHost={load.data.ownHost} />{/if}

{#each surging as s (s.name)}
  <p class="mb-4 border-[1.5px] border-warning px-4 py-3 text-warning">
    <strong>Ungewöhnlich viel Verkehr bei „{s.title}“: {number(s.challenges)} Aufgaben in {s.hours === 1 ? `einer Stunde, sonst höchstens ${number(s.usual)}` : `${s.hours} Stunden, sonst etwa ${number(s.usual)} am Tag`}.</strong>
    Es wird niemand deshalb abgewiesen.
    <a href="/integrations/{s.name}" use:link class="lk ml-1">Zum Eingangsweg</a>
  </p>
{/each}

{#if !load.data}
  {#if !load.error}<Skeleton overview />{/if}
{:else if rows.length === 0}
  <Card tone="panel">
    <div class="grid justify-items-center py-4 text-center">
      <Seal name="Torwache" state="off" size="size-20" />
      <h2 class="mt-3 mb-1">Noch kein Eingangsweg</h2>
      <p class="mx-auto mb-4 max-w-md text-muted-foreground">Lege für jedes Formular, das geschützt werden soll, einen Eingangsweg an. Danach siehst du hier, wie viele Besucher durchgekommen sind.</p>
      <Button onclick={open}>Eingangsweg anlegen</Button>
    </div>
  </Card>
{:else}
  <div class="grid gap-4">
    <div class="grid grid-cols-2 border-y-[1.5px] border-border lg:grid-cols-4">
      {#each [
        ['Aufgaben ausgegeben', sum.challenge ?? 0, `davon gelöst ${percent(sum.solved, sum.challenge)} %`],
        ['Prüfungen bestanden', sum.passed ?? 0, `${percent(sum.passed, (sum.passed ?? 0) + (sum.rejected ?? 0))} % aller Einsendungen`],
        ['Abgewiesen', sum.rejected ?? 0, reasons[0] ? `meist: ${reasons[0].text}` : 'niemand'],
        ['Erschwert', raisedOf(sum), `davon Tor-Netz: ${number(sum.tor_raised ?? 0)}`],
      ] as [label, value, note], i}
        <div class="border-hairline px-3 py-3.5 sm:px-5 {i % 2 ? 'border-l-[1.5px]' : ''} {i > 1 ? 'border-t-[1.5px] lg:border-t-0' : ''} {i === 2 ? 'lg:border-l-[1.5px]' : ''}">
          <p>{label}</p>
          <p class="figure {label === 'Abgewiesen' && value ? 'text-destructive' : ''}" data-testid="tile-{label}"><Count value={value as number} /></p>
          <p class="text-sm text-muted-foreground">{note}</p>
        </div>
      {/each}
    </div>
    <div class="grid gap-4 lg:grid-cols-[3fr_2fr]">
      <Card title="Verlauf"><Chart bars={bars(load.data.range, counted)} /></Card>
      <Card title="Gründe für Abweisungen">
        {#if reasons.length}
          <ul>
            {#each reasons as r}<li class="flex justify-between gap-3 border-b-[1.5px] border-hairline py-3"><span>{r.text}</span><strong>{number(r.count)}</strong></li>{/each}
          </ul>
        {:else}
          <p class="text-muted-foreground">In diesem Zeitraum wurde niemand abgewiesen.</p>
        {/if}
        <p class="mt-3 text-sm text-muted-foreground">Gespeichert ohne IP-Adressen und ohne Formularinhalte.</p>
      </Card>
    </div>
    <Card title="Eingangswege">
      {#snippet actions()}<Button onclick={open}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>Eingangsweg anlegen</Button>{/snippet}
      <ul>
        <li class="hidden grid-cols-[3.25rem_minmax(0,2.8fr)_minmax(0,2fr)_minmax(0,1.3fr)_minmax(0,0.9fr)_minmax(0,0.9fr)_1rem] gap-3 border-b-[1.5px] border-border pb-2 text-sm text-muted-foreground xl:grid" aria-hidden="true">
          <span></span><span>Name</span><span>Website</span><span>Zustand</span><span class="text-right">Bestanden</span><span class="text-right">Abgewiesen</span><span></span>
        </li>
        {#each rows as w (w.name)}
          <li animate:flip={move} in:drawIn out:close class="row relative grid grid-cols-[3.25rem_1fr_auto] items-center gap-x-3 gap-y-0.5 border-b-[1.5px] border-hairline py-2.5 pr-5 hover:bg-card xl:grid-cols-[3.25rem_minmax(0,2.8fr)_minmax(0,2fr)_minmax(0,1.3fr)_minmax(0,0.9fr)_minmax(0,0.9fr)_1rem] xl:pr-0">
            <span class="row-span-3 self-center xl:row-span-1"><Seal name={w.name} state={sealOf(w.state)} travel={w.name} /></span>
            <a href="/integrations/{w.name}" use:link class="title col-span-2 break-words hyphens-auto after:absolute after:inset-0 xl:col-span-1 {w.removed ? 'text-muted-foreground' : ''}">{w.title}</a>
            <span class="order-3 col-span-2 min-w-0 text-sm break-words text-muted-foreground xl:order-none xl:col-span-1 xl:text-base">{w.values?.hosts.value.join(', ') ?? ''}</span>
            <span class="order-2 col-span-2 xl:order-none xl:col-span-1"><Badge state={w.state} />{#if w.removed}<span class="text-muted-foreground">{' '}am {date(w.removed_at)}</span>{/if}</span>
            <span class="order-4 col-start-2 text-sm tabular-nums xl:order-none xl:col-start-auto xl:text-right xl:text-base">{number(w.passed)}<span class="ml-1 xl:sr-only">bestanden</span></span>
            <span class="order-5 text-right text-sm tabular-nums xl:order-none xl:text-base">{number(w.rejected)}<span class="ml-1 xl:sr-only">abgewiesen</span></span>
            <span class="arrow absolute top-1/2 right-0 -translate-y-1/2 text-xl xl:static xl:translate-y-0 xl:justify-self-end" aria-hidden="true">›</span>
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
        <div class="grid gap-2">
          <Label for="title">Name</Label>
          <Input id="title" aria-invalid={titleWrong || undefined} aria-describedby={titleWrong ? 'create-error' : undefined} required maxlength={80} placeholder="z. B. Kontaktformular" bind:value={title} />
          <p class="text-sm text-muted-foreground">Nur für dich, z. B. in der Statistik.</p>
        </div>
        <div class="grid gap-2">
          <Label for="host">Website, auf der das Formular steht</Label>
          <Input id="host" required placeholder="www.example.org" aria-invalid={hostWrong || undefined} aria-describedby={hostWrong ? 'create-error' : undefined} bind:value={host} />
        </div>
        {#if failed}<p id="create-error" role="alert" class="text-destructive">{failed}</p>{/if}
        <div class="flex justify-end gap-2">
          <Button variant="outline" onclick={() => (creating = null)}>Abbrechen</Button>
          <Button type="submit" work={previewing.state} disabled={busy}>Vorschau ansehen</Button>
        </div>
      </form>
    {:else}
      <dl class="mb-4 grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] gap-x-4 gap-y-1">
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
        <Button variant="outline" onclick={() => (previewing.reset(), (creating = 'form'))}>Zurück</Button>
        <Button work={saving.state} disabled={busy} onclick={save}>Anlegen</Button>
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
