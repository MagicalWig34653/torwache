<script lang="ts">
  import { api } from '$lib/api';
  import { when } from '$lib/format';
  import { Load } from '$lib/load.svelte';
  import { Button } from '$lib/components/ui/button';
  import { Input } from '$lib/components/ui/input';
  import { Label } from '$lib/components/ui/label';
  import Card from '$lib/components/Card.svelte';
  import Confirm from '$lib/components/Confirm.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';
  import { close, drawIn, flow, tear, move } from '$lib/motion';
  import { Work } from '$lib/work.svelte';
  import { flip } from 'svelte/animate';
  const work = new Work();

  const load = new Load(async () => api('GET', '/admin/v1/domains'));
  load.reload();

  let name = $state('');
  let failed = $state('');
  let busy = $state('');
  let removing = $state<string | null>(null);
  let asking = $state<string | null>(null);

  const states: Record<string, [string, string]> = {
    active: ['Aktiv', 'text-success'],
    failed: ['Prüfung nicht bestanden', 'text-destructive'],
    pending: ['Noch nicht geprüft', 'text-warning'],
  };

  async function act(what: string, run: () => Promise<unknown>) {
    busy = what;
    failed = '';
    addFailed = false;
    const stop = flow();
    try {
      await work.run(async () => {
        await run();
        await load.reload();
      });
    } catch (e) {
      failed = (e as Error).message;
      if ((addFailed = what === 'add')) tear(document.querySelector('#domain'));
    }
    stop();
    busy = '';
  }

  let addFailed = $state(false);

  const path = (domain: string) => `/admin/v1/domains/${encodeURIComponent(domain)}`;

  function add(e: SubmitEvent) {
    e.preventDefault();
    const domain = name.trim().toLowerCase().replace(/^[a-z]+:\/\//, '').replace(/[/?#].*$/, '');
    // the first domain changes where forms are served
    if (load.data!.domains.length) act('add', () => put(domain));
    else asking = domain;
  }

  async function put(domain: string) {
    await api('PUT', path(domain));
    name = '';
  }
</script>

<h1>Domains</h1>
<p class="mb-5 max-w-2xl text-muted-foreground">
  Eigene Adressen, unter denen Torwache für deine Formulare erreichbar ist, z. B. pruefung.example.org. Ohne eingetragene
  Domain gilt einfach die Adresse dieses Servers. Sobald eine eingetragen ist, erhalten Besucher die Prüfung nur noch unter
  aktiven Domains.
</p>

{#if failed && !addFailed}<p role="alert" class="mb-3 text-destructive">{failed}</p>{/if}

{#if load.error}
  <LoadError message={load.error} retry={() => load.reload()} />
{:else if !load.data}
  <Skeleton />
{:else}
  <div class="grid gap-4">
    <Card title="Domain eintragen">
      <form class="flex flex-wrap items-end gap-2" onsubmit={add}>
        <div class="grid min-w-0 flex-1 gap-1">
          <Label for="domain">Domain</Label>
          <Input id="domain" required aria-invalid={addFailed || undefined} aria-describedby={addFailed ? 'domain-error' : undefined} placeholder="pruefung.example.org" bind:value={name} />
        </div>
        <Button type="submit" work={busy === 'add' ? work.state : ''} disabled={busy !== ''}>Eintragen</Button>
      </form>
      {#if addFailed}<p id="domain-error" role="alert" class="mt-1 text-sm text-destructive">{failed}</p>{/if}
    </Card>

    {#each load.data.domains as d (d.name)}
      <div animate:flip={move} in:drawIn out:close>
      <Card title={d.name}>
        {#snippet actions()}<span class="{states[d.state]?.[1]}">{states[d.state]?.[0]}</span>{/snippet}
        <p class="mb-2">{d.status_text}</p>
        {#each d.problems.filter((text: string) => !d.status_text.includes(text)) as problem}<p class="mb-2 text-destructive">{problem}</p>{/each}
        {#each d.notes.filter((text: string) => !d.status_text.includes(text)) as note}<p class="mb-2 text-sm text-muted-foreground">{note}</p>{/each}
        {#if d.dns_records.length && !d.active}
          <p class="mb-1 font-medium">Diese Einträge beim Anbieter deiner Domain anlegen (DNS):</p>
          <ul class="mb-3">
            {#each d.dns_records as record}
              <li class="grid grid-cols-[4rem_1fr] gap-x-3 border-b-[1.5px] border-hairline py-2 text-sm">
                <strong>{record.type}</strong>
                <span class="min-w-0"><code class="inline-block max-w-full break-all">{record.name}</code> zeigt auf <code class="inline-block max-w-full break-all">{record.value}</code>{#if record.alternative_to}<span class="text-muted-foreground"> (statt des Eintrags {record.alternative_to})</span>{/if}</span>
              </li>
            {/each}
          </ul>
        {/if}
        <div class="flex flex-wrap items-center justify-between gap-2">
          <p class="text-sm text-muted-foreground">{d.checked_ms ? `Zuletzt geprüft am ${when(d.checked_ms)}` : ''}</p>
          <div class="ml-auto flex gap-2">
            <Button variant="outline" work={busy === d.name ? work.state : ''} disabled={busy !== ''} onclick={() => act(d.name, () => api('POST', `${path(d.name)}/check`))}>
              {busy === d.name ? 'Wird geprüft …' : 'Jetzt prüfen'}
            </Button>
            <Button variant="destructive" onclick={() => (removing = d.name)}>Entfernen</Button>
          </div>
        </div>
      </Card>
      </div>
    {/each}
    {#if !load.data.domains.length}
      <p class="text-muted-foreground">Noch keine eigene Domain eingetragen. Das ist nur nötig, wenn Torwache unter einer anderen Adresse erreichbar sein soll.</p>
    {/if}
  </div>
{/if}

{#if asking}
  <Confirm
    title="{asking} eintragen?"
    text="{load.data.notice} Aktiv ist eine neue Domain erst nach bestandener Prüfung."
    action="Trotzdem eintragen"
    run={async () => {
      await put(asking!);
      await load.reload();
    }}
    close={() => (asking = null)}
  />
{/if}

{#if removing}
  <Confirm
    title="{removing} entfernen?"
    text="Torwache antwortet unter dieser Adresse nicht mehr. Formulare, die sie verwenden, funktionieren dann nicht."
    action="Domain entfernen"
    run={async () => {
      await api('DELETE', path(removing!));
      await load.reload();
    }}
    close={() => (removing = null)}
  />
{/if}
