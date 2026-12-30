<script lang="ts">
  import { guardLeaving } from '$lib/router.svelte';
  import { api } from '$lib/api';
  import { Load } from '$lib/load.svelte';
  import { differences, Draft } from '$lib/draft.svelte';
  import { sentence } from '$lib/settings';
  import Card from '$lib/components/Card.svelte';
  import Changes from '$lib/components/Changes.svelte';
  import Checks from '$lib/components/Checks.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import SaveBar from '$lib/components/SaveBar.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';

  const load = new Load(async () => {
    const [defaults, history] = await Promise.all([
      api('GET', '/admin/v1/defaults'),
      api('GET', '/admin/v1/changes?integration=&limit=200'),
    ]);
    return { defaults, history: history.changes };
  });
  load.reload();

  const draft = new Draft(() => '/admin/v1/defaults');
  $effect(() => guardLeaving(() => draft.dirty));
  const shown = $derived(draft.preview?.values ?? load.data?.defaults.values);
  const lines = $derived(load.data && shown ? differences(load.data.defaults.values, shown) : []);
  const own = $derived(
    load.data ? draft.preview?.integrations?.length ?? load.data.defaults.integrations.length : 0,
  );
  const history = $derived((load.data?.history ?? []).map((c: any) => ({ ...c, text: sentence(c) })));
</script>

<h1>Standardwerte</h1>
<p class="mb-5 max-w-2xl text-muted-foreground">Diese Werte gelten für jeden Eingangsweg, der keinen eigenen hat.</p>

{#if load.error}
  <LoadError message={load.error} retry={() => load.reload()} />
{:else if !load.data || !shown}
  <Skeleton />
{:else}
  <div class="grid gap-4">
    <Card title="Einstellungen">
      <Checks {shown} draft={draft.patch} edit={(p) => draft.edit(p)} origin="defaults" error={draft.error} previewFailed={draft.previewFailed} />
    </Card>
    <Card title="Änderungen"><Changes changes={history} empty="Noch keine Änderungen an den Standardwerten." /></Card>
  </div>
  <SaveBar
    {draft}
    {lines}
    note={own === 1 ? 'Betrifft 1 Eingangsweg, soweit er keinen eigenen Wert hat. Gilt nur für neue Besucher.' : `Betrifft ${own} Eingangswege, soweit sie keine eigenen Werte haben. Gilt nur für neue Besucher.`}
    save={() => draft.save(() => load.reload())}
  />
{/if}
