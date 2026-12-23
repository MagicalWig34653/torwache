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
    const [defaults, lists, history] = await Promise.all([
      api('GET', '/admin/v1/defaults'),
      api('GET', '/admin/v1/ip-lists'),
      api('GET', '/admin/v1/changes?limit=200'),
    ]);
    const loaded = lists.ip_lists.map((l: any) => l.name);
    return { defaults, loaded, history: history.changes.filter((c: any) => !c.integration) };
  });
  load.reload();

  const draft = new Draft(() => '/admin/v1/defaults');
  $effect(() => guardLeaving(() => draft.dirty));
  // a list that is not set up on the server cannot be switched on
  const marked = (values: any) => ({
    ...values,
    ip_lists: Object.fromEntries(
      Object.entries<any>(values.ip_lists).map(([k, v]) => [k, { ...v, loaded: load.data!.loaded.includes(k) }]),
    ),
  });
  // the answer of a dry run has no resolved defaults: resolve them here from the current ones
  const shown = $derived.by(() => {
    if (!load.data) return null;
    const values = structuredClone($state.snapshot(load.data.defaults.values)) as any;
    const apply = (into: any, patch: any) => {
      for (const [k, v] of Object.entries<any>(patch)) {
        if (!into[k]) continue;
        if ('value' in into[k] && (v === null || typeof v !== 'object' || Array.isArray(v))) {
          if (v !== null) into[k] = { value: v, from: 'defaults' };
          else into[k] = { ...into[k], from: 'built_in' };
        } else if (v !== null) apply(into[k], v);
      }
    };
    apply(values, draft.patch);
    return marked(values);
  });
  const lines = $derived(load.data && shown ? differences(marked(load.data.defaults.values), shown) : []);
  const own = $derived(
    load.data ? draft.preview?.integrations?.length ?? load.data.defaults.integrations.length : 0,
  );
  const history = $derived((load.data?.history ?? []).map((c: any) => ({ ...c, text: sentence(c) })));
</script>

<h1 class="text-2xl font-bold">Standardwerte</h1>
<p class="mb-5 max-w-2xl text-muted-foreground">Diese Werte gelten für jeden Eingangsweg, der keinen eigenen hat.</p>

{#if load.error}
  <LoadError message={load.error} retry={() => load.reload()} />
{:else if !load.data || !shown}
  <Skeleton />
{:else}
  <div class="grid gap-4">
    <Card title="Einstellungen">
      <Checks {shown} draft={draft.patch} edit={(p) => draft.edit(p)} origin="defaults" />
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
