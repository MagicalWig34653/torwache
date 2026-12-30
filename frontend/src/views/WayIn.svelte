<script lang="ts">
  import { api, ApiError } from '$lib/api';
  import { date, hostOf, number } from '$lib/format';
  import { Load } from '$lib/load.svelte';
  import { go, link, guardLeaving, route } from '$lib/router.svelte';
  import { session } from '$lib/session.svelte';
  import { differences, Draft, effect as visitorEffect } from '$lib/draft.svelte';
  import { sealOf, sentence, stateNames } from '$lib/settings';
  import { bars, raisedOf, ranges, spanOf, statsPath, totals, type Period } from '$lib/stats';
  import { Button } from '$lib/components/ui/button';
  import { Input } from '$lib/components/ui/input';
  import { Label } from '$lib/components/ui/label';
  import Badge from '$lib/components/Badge.svelte';
  import Card from '$lib/components/Card.svelte';
  import Changes from '$lib/components/Changes.svelte';
  import Count from '$lib/components/Count.svelte';
  import { calm, close, drawIn, move } from '$lib/motion';
  import { flip } from 'svelte/animate';
  import Chart from '$lib/components/Chart.svelte';
  import Checks from '$lib/components/Checks.svelte';
  import Confirm from '$lib/components/Confirm.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import DomainWarning from '$lib/components/DomainWarning.svelte';
  import { domainBlock } from '$lib/domains';
  import Install from '$lib/components/Install.svelte';
  import Rejections from '$lib/components/Rejections.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import SaveBar from '$lib/components/SaveBar.svelte';
  import Seal from '$lib/components/Seal.svelte';
  import Secret from '$lib/components/Secret.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';
  import Switch from '$lib/components/Switch.svelte';

  let { name }: { name: string } = $props();
  const week = ranges[1];
  const year = ranges[3];
  const path = () => `/admin/v1/integrations/${encodeURIComponent(name)}`;
  let missing = $state(false);
  const statsOf = async (period: Period) => (await api('GET', statsPath(period, name))).integrations[name];
  const historyOf = async () => (await api('GET', `/admin/v1/changes?integration=${encodeURIComponent(name)}&limit=50`)).changes as any[];
  // of a deleted way in only its numbers and changes are left to see
  async function deleted() {
    const gone = ((await api('GET', '/admin/v1/integrations')).removed as any[]).find((w) => w.name === name);
    if (!gone) return null;
    // up to the deletion: a year later the last twelve months would hold nothing
    const period = spanOf(year, gone.removed_at);
    const [stats, history] = await Promise.all([statsOf(period), historyOf()]);
    return { gone, way: undefined, stats, history, period, blocked: false, unreachable: false, ownHost: null };
  }
  const load = new Load(async () => {
    try {
      const way = await api('GET', path());
      const period = spanOf(week);
      const [stats, history, domains] = await Promise.all([statsOf(period), historyOf(), api('GET', '/admin/v1/domains')]);
      return { gone: undefined, way, stats, history, period, ...domainBlock(domains) };
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 404)) throw e;
      const rest = await deleted();
      if (rest) return rest;
      missing = true;
      throw e;
    }
  });
  load.reload();

  const draft = new Draft(path);
  $effect(() => guardLeaving(() => draft.dirty));
  $effect(() => {
    if (load.data) document.title = `${(load.data.gone ?? load.data.way).title} · Torwache`;
  });
  const way = $derived(load.data?.way);
  const shown = $derived(draft.preview?.integration ?? way);
  const sum = $derived(load.data?.stats ? totals([load.data.stats]) : {});
  const lines = $derived.by(() => {
    if (!way || !shown) return [];
    const out = differences(way.values, shown.values);
    if (way.title !== shown.title) out.unshift(`Name „${shown.title}“`);
    return out;
  });
  const note = $derived(way && shown ? `${visitorEffect(way.values, shown.values, sum)}Gilt nur für neue Besucher.` : '');
  const history = $derived((load.data?.history ?? []).map((c) => ({ ...c, text: sentence(c) })));

  let newHost = $state('');
  let dialog = $state<'install' | 'rotate' | 'delete' | 'host' | null>(null);
  let secret = $state('');

  let hostError = $state('');
  async function addHost(e: SubmitEvent) {
    e.preventDefault();
    const host = hostOf(newHost);
    const hosts = shown.values.hosts.value;
    if (host && !hosts.includes(host)) {
      // asked first, so that a wrong address never becomes an entry
      try {
        await api('PATCH', `${path()}?dry_run=true`, { hosts: [...hosts, host] });
      } catch (error) {
        hostError = (error as Error).message;
        return;
      }
      draft.edit({ hosts: [...hosts, host] });
    }
    newHost = '';
    dialog = null;
  }

  async function rotate() {
    const answer = await api('POST', `${path()}/secret`);
    secret = answer.secret;
    load.reload(); // not awaited: the question must be gone when the new key shows
  }

  let torn = $state(false);
  async function remove() {
    await api('DELETE', path());
    draft.discard(); // nothing left to save: a later save would create the way again
    dialog = null; // the question is gone, so that the seal is seen tearing
    torn = true; // and nothing on this page can be used any more
    scrollTo(0, 0); // the button is far down, the seal at the top
    const here = route.path;
    if (!calm()) await new Promise((done) => setTimeout(done, 540));
    if (route.path !== here) return; // already somewhere else
    go('/', true); // nothing typed on a deleted page is worth a question
  }
</script>

<!-- three parts, as under the name of a way in in the design -->
{#snippet figures(span: string)}
  <dl class="mb-4 grid grid-cols-3 border-y-[1.5px] border-border" data-testid="way-figures">
    {#each [['Bestanden', sum.passed ?? 0], ['Abgewiesen', sum.rejected ?? 0], ['Erschwert', raisedOf(sum)]] as [label, value], i}
      <div class="min-w-0 border-hairline py-3.5 {i ? 'border-l-[1.5px] px-3 sm:px-5' : 'pr-3'}">
        <dt>{label}</dt>
        <dd class="figure {label === 'Abgewiesen' && value ? 'text-destructive' : ''}"><Count value={value as number} /></dd>
        <dd class="text-sm text-muted-foreground">{span}</dd>
      </div>
    {/each}
  </dl>
{/snippet}

<p class="mb-2 text-sm text-muted-foreground"><a href="/" use:link class="lk inline-block py-1">Übersicht</a> › {(load.data?.gone ?? way)?.title ?? 'Eingangsweg'}</p>

{#if missing}
  <h1 class="my-2">Diesen Eingangsweg gibt es nicht</h1>
  <p class="text-muted-foreground">Vielleicht wurde er vor mehr als 13 Monaten gelöscht. <a href="/" use:link class="lk text-link">Zur Übersicht</a></p>
{:else if load.error}
  <div class="mt-3"><LoadError message={load.error} retry={() => load.reload()} /></div>
{:else if !load.data}
  <div class="mt-3"><Skeleton /></div>
{:else if load.data.gone}
  {@const gone = load.data.gone}
  <div class="mb-4 flex flex-wrap items-end justify-between gap-3">
    <div class="flex min-w-0 items-center gap-3 sm:gap-4">
      <Seal {name} state="off" size="size-12 sm:size-20" travel={name} />
      <div class="min-w-0">
        <h1 class="break-words hyphens-auto max-sm:text-[1.625rem]">{gone.title}</h1>
        <Badge state={gone.state} />
      </div>
    </div>
  </div>
  <p class="mb-4 border-[1.5px] border-border px-4 py-3">
    <strong>Gelöscht am {date(gone.removed_at)}.</strong>
    Statistik und Änderungen bleiben bis zum {date(gone.visible_until)} sichtbar. Einstellen oder zurückholen lässt sich der Eingangsweg nicht.
  </p>
  {@render figures('in 12 Monaten')}
  <div class="grid gap-4">
    <Card title="12 Monate bis zur Löschung">
      <Chart bars={bars(load.data.period, load.data.stats ? [load.data.stats] : [])} />
    </Card>
    <Rejections {name} period={load.data.period} fixed />
    <Card title="Änderungen">
      <Changes changes={history} empty="Keine Änderungen gespeichert." />
    </Card>
  </div>
{:else}
  <div class="contents" inert={torn}>
  <div class="mb-4 flex flex-wrap items-end justify-between gap-3">
    <div class="flex min-w-0 items-center gap-3 sm:gap-4">
      <Seal {name} state={torn ? 'bad' : sealOf(load.data.unreachable ? 'unreachable' : way.state)} size="size-12 sm:size-20" travel={name} />
      <div class="min-w-0">
        <h1 class="break-words hyphens-auto max-sm:text-[1.625rem]">{shown.title}</h1>
        <Badge state={load.data.unreachable ? 'unreachable' : way.state} />
      </div>
    </div>
    <div class="flex items-center gap-3">
      <span aria-hidden="true">Aktiv</span>
      <Switch label="Schutz aktiv" checked={shown.values.active.value === 'on'} change={(on) => draft.edit({ active: on ? 'on' : 'off' })} />
    </div>
  </div>

  {#if load.data.blocked}<DomainWarning ownHost={load.data.ownHost} />{/if}

  {#if way.state !== 'ok'}
    <p class="mb-4 border-[1.5px] border-warning px-4 py-3 text-warning">
      <strong>{stateNames[way.state]?.[0]}.</strong>
      {#if way.state === 'off'}Jede Einsendung wird ungeprüft durchgelassen. Oben bei „Aktiv“ wieder einschalten.
      {:else if way.state === 'secret_missing'}Torwache kann den geheimen Schlüssel nicht lesen. Erneuere ihn unten und trage den neuen im Formular-System ein.
      {:else if way.values.min_age.mode.value === 'off'}Die Mindestzeit ist hier ausgeschaltet; auch sehr schnelle Einsendungen kommen durch. Unten bei „Mindestzeit“ wieder einschalten.
      {:else if way.values.rate.mode.value === 'off'}Die Versuche je Adresse sind hier nicht begrenzt. Unten bei „Versuche je Adresse“ wieder einschalten.
      {:else}Ein gespeicherter Wert passt nicht mehr. Prüfe die Websites und die Einstellungen.{/if}
    </p>
  {/if}

  {@render figures('in 7 Tagen')}

  <div class="grid gap-4">
    <div class="grid gap-4 lg:grid-cols-[3fr_2fr]">
      <Card title="Verlauf">
        <Chart bars={bars(load.data.period, load.data.stats ? [load.data.stats] : [])} />
      </Card>
      <Card title="Allgemein">
        <div class="mb-4 grid gap-2">
          <Label for="title">Name</Label>
          <Input id="title" aria-invalid={/Namen/.test(draft.error) || undefined} maxlength={80} value={shown.title} onchange={(e: Event) => draft.edit({ title: (e.currentTarget as HTMLInputElement).value.trim() || null })} />
        </div>
        <p class="mb-1 text-sm font-medium">Websites, auf denen das Formular steht</p>
        <ul class="mb-4 flex flex-wrap items-center gap-2">
          {#each shown.values.hosts.value as host (host)}
            <li animate:flip={move} in:drawIn out:close class="flex items-center gap-1 border-[1.5px] border-input py-1 pr-1 pl-3 text-sm break-all">
              {host}
              {#if shown.values.hosts.value.length > 1}
                <button type="button" class="relative size-7 after:absolute after:-inset-2" aria-label="{host} entfernen" onclick={() => draft.edit({ hosts: shown.values.hosts.value.filter((h: string) => h !== host) })}>×</button>
              {:else}<span class="w-2"></span>{/if}
            </li>
          {/each}
          <li><button type="button" class="lk min-h-11 text-link" onclick={() => ((hostError = ''), (dialog = 'host'))}>Website hinzufügen</button></li>
        </ul>
        <p class="mb-1 text-sm font-medium">Kennung für die Website</p>
        <p class="break-all"><code class="mr-3">{way.sitekey}</code> <button type="button" class="lk min-h-11 text-link" onclick={() => (dialog = 'install')}>Einbau-Anleitung</button></p>
        <p class="text-sm text-muted-foreground">Steht öffentlich im Formular und sagt Torwache, welcher Eingangsweg gemeint ist.</p>
      </Card>
    </div>

    <Rejections {name} period={load.data.period} />

    <Card title="Einstellungen">
      <p class="mb-1 text-sm text-muted-foreground">Ohne eigenen Wert gilt der Standardwert.</p>
      <Checks shown={shown.values} draft={draft.patch} edit={(p) => draft.edit(p)} origin="way" error={draft.error} />
    </Card>

    <Card title="Änderungen">
      <Changes changes={history} empty="Noch keine Änderungen." />
    </Card>

    <Card tone="danger">
      <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div>
          <p class="title">Geheimen Schlüssel erneuern</p>
          <p class="text-sm text-muted-foreground">Der alte gilt danach nicht mehr; das Formular-System braucht den neuen.</p>
        </div>
        <Button variant="outline" onclick={() => (dialog = 'rotate')}>Erneuern …</Button>
      </div>
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div>
          <p class="title">Eingangsweg löschen</p>
          <p class="text-sm text-muted-foreground">Das Formular ist danach nicht mehr geschützt. Statistik und Änderungen bleiben 13 Monate sichtbar.</p>
        </div>
        <Button variant="destructive" onclick={() => (dialog = 'delete')}>Löschen …</Button>
      </div>
    </Card>
  </div>

  <SaveBar {draft} {lines} {note} save={() => draft.save(() => load.reload())} />
  </div>
{/if}

{#if dialog === 'host'}
  <Dialog title="Website hinzufügen" close={() => (dialog = null)}>
    <form class="grid gap-3" onsubmit={addHost}>
      <div class="grid gap-2"><Label for="host">Website, auf der das Formular steht</Label><Input id="host" required placeholder="shop.example.org" aria-invalid={hostError ? true : undefined} aria-describedby={hostError ? 'host-error' : undefined} oninput={() => (hostError = '')} bind:value={newHost} /></div>
      {#if hostError}<p id="host-error" role="alert" class="text-destructive">{hostError}</p>{/if}
      <div class="flex justify-end gap-2">
        <Button variant="outline" onclick={() => (dialog = null)}>Abbrechen</Button>
        <Button type="submit">Übernehmen</Button>
      </div>
    </form>
  </Dialog>
{:else if dialog === 'install'}
  <Dialog title="Einbau-Anleitung" close={() => (dialog = null)}>
    <Install sitekey={way.sitekey} publicUrl={session.me?.public_url ?? null} />
    <div class="flex justify-end"><Button onclick={() => (dialog = null)}>Schließen</Button></div>
  </Dialog>
{:else if dialog === 'rotate'}
  <Confirm
    title="Geheimen Schlüssel erneuern?"
    text="Der alte Schlüssel gilt sofort nicht mehr. Bis der neue im Formular-System steht, werden alle Einsendungen dort abgelehnt."
    action="Schlüssel erneuern"
    run={rotate}
    close={() => (dialog = null)}
  />
{:else if dialog === 'delete'}
  <Confirm
    title="„{way.title}“ löschen?"
    text="Das Formular ist danach nicht mehr geschützt, und Einsendungen lassen sich nicht mehr prüfen. Statistik und Änderungen bleiben 13 Monate unter „Gelöscht“ in der Übersicht. Zurückholen lässt sich der Eingangsweg nicht."
    action="Eingangsweg löschen"
    run={remove}
    close={() => (dialog = null)}
  />
{/if}

{#if secret}
  <Secret title="Neuer Schlüssel: jetzt sichern" {secret} sitekey={way.sitekey} publicUrl={session.me?.public_url ?? null} close={() => (secret = '')} />
{/if}
