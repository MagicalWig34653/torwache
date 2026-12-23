<script lang="ts">
  import { api } from '$lib/api';
  import { number } from '$lib/format';
  import { Load } from '$lib/load.svelte';
  import { listNames } from '$lib/settings';
  import { Button } from '$lib/components/ui/button';
  import Card from '$lib/components/Card.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';
  import { flow } from '$lib/motion';
  import { Work } from '$lib/work.svelte';
  const work = new Work();

  const load = new Load(async () => (await api('GET', '/admin/v1/ip-lists')).ip_lists as any[]);
  load.reload();
  let note = $state('');
  let failed = $state('');
  let busy = $state(false);
  // leaving the page ends the waiting and the running band
  let gone = false;
  let stop = () => {};
  $effect(() => () => ((gone = true), stop()));

  async function refresh() {
    busy = true;
    failed = note = '';
    stop = flow();
    try {
      await work.run(async () => {
      await api('POST', '/admin/v1/ip-lists/refresh');
      note = 'Die Listen werden jetzt geholt. Das dauert ein paar Sekunden.';
      for (const wait of [3000, 5000, 10000]) {
        await new Promise((r) => setTimeout(r, wait));
        if (gone) return;
        await load.reload();
      }
      });
      note = 'Die Listen wurden angefragt. Unten siehst du den neuen Stand.';
    } catch (e) {
      failed = (e as Error).message;
    }
    stop();
    busy = false;
  }

  const age = (hours: number | null) =>
    hours === null ? 'noch nie geholt' : hours < 1 ? 'gerade eben' : hours < 48 ? `vor ${hours} Std.` : `vor ${Math.floor(hours / 24)} Tagen`;
</script>

<div class="mb-5 flex flex-wrap items-end justify-between gap-3">
  <div>
    <h1>IP-Listen</h1>
    <p class="max-w-2xl text-muted-foreground">Öffentliche Listen von Internet-Adressen, die oft für Missbrauch genutzt werden. Sie weisen nie jemanden ab; je nach Einstellung zählen sie nur oder machen die Aufgabe schwerer.</p>
  </div>
  {#if load.data?.length}<Button work={work.state} disabled={busy} onclick={refresh}>Jetzt aktualisieren</Button>{/if}
</div>

{#if note}<p role="status" class="stamped mb-3 text-muted-foreground">{note}</p>{/if}
{#if failed}<p role="alert" class="mb-3 text-destructive">{failed}</p>{/if}

{#if load.error}
  <LoadError message={load.error} retry={() => load.reload()} />
{:else if !load.data}
  <Skeleton />
{:else if !load.data.length}
  <Card tone="panel">
    <h2 class="mb-1">Keine Liste eingerichtet</h2>
    <p class="text-muted-foreground">Auf diesem Server sind alle IP-Listen abgeschaltet. Wer Torwache betreibt, kann sie in der Konfiguration des Servers wieder einschalten.</p>
  </Card>
{:else}
  <!-- one framed panel, the lists parted by lines -->
  <div class="frame divide-y-[1.5px] divide-hairline px-5 py-3 sm:px-7">
    {#each load.data as list (list.name)}
      <div class="py-3">
      <Card title={listNames[list.name] ?? list.name}>
        {#if list.state === 'stale'}
          <p class="mb-3 border-[1.5px] border-warning px-4 py-3 text-warning">Die Liste ist veraltet ({age(list.age_hours)}). Torwache versucht es weiter; bis dahin gilt der alte Stand.</p>
        {:else if list.state !== 'ok'}
          <p class="mb-3 border-[1.5px] border-destructive px-4 py-3 text-destructive">Die Liste ist nicht geladen und wirkt deshalb nicht. Torwache versucht es weiter.</p>
        {/if}
        <dl class="grid grid-cols-3 gap-3">
          <div><dt class="text-sm text-muted-foreground">Stand</dt><dd class="font-semibold">{age(list.age_hours)}</dd></div>
          <div><dt class="text-sm text-muted-foreground">Einträge</dt><dd class="font-semibold">{number(list.entries)}</dd></div>
          <div><dt class="text-sm text-muted-foreground">Treffer in 7 Tagen</dt><dd class="font-semibold">{number(list.hits)}</dd></div>
        </dl>
      </Card>
      </div>
    {/each}
  </div>
{/if}
