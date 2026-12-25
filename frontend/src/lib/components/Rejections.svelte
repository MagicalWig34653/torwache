<!-- Who was turned away, by website, form and step: the same numbers an assistant gets with get_rejections. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '$lib/api';
  import { number } from '$lib/format';
  import { Load } from '$lib/load.svelte';
  import { ranges, spanOf } from '$lib/stats';
  import { Button } from '$lib/components/ui/button';
  import Card from '$lib/components/Card.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import RangeChoice from '$lib/components/RangeChoice.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';

  /** `end`: the day a way in was deleted; its twelve months before that are shown, without a choice. */
  let { name, end }: { name: string; end?: number } = $props();
  // counted per day, so there is no choice of 24 hours
  const offered = ranges.slice(1);
  // a deleted page never becomes a living one, so this is read once
  let range = $state.raw(untrack(() => (end ? ranges[3] : ranges[1])));
  let all = $state(false);
  const load = new Load(() => {
    const { from, to } = spanOf(range, end);
    return api('GET', `/admin/v1/rejections?${new URLSearchParams({ integration: name, from: String(from), to: String(to) })}`);
  });
  $effect(() => {
    range;
    load.reload();
  });

  // host names and form ids come from outside: shown as text only
  const website = (host: string) => (host === '' ? 'Keine Website genannt' : host === '*' ? 'Sonstige Adressen' : host);
  const form = (id: string) => (id === '' ? '' : id === '*' ? 'weitere Formulare' : `Formular „${id}“`);
  const steps: Record<string, string> = { check: 'beim Start der Prüfung', submit: 'beim Abschicken' };
  // the days are days in UTC
  const day = (ms: number) => new Date(ms).toLocaleDateString('de-DE', { timeZone: 'UTC', day: '2-digit', month: '2-digit', year: 'numeric' });

  const rows = $derived.by(() => {
    const sums = new Map<string, { key: string; hostname: string; form: string; step: string; reason: string; count: number; last: number }>();
    for (const r of load.data?.rows ?? []) {
      const key = JSON.stringify([r.hostname, r.form, r.step, r.reason]);
      const sum = sums.get(key) ?? { ...r, key, count: 0, last: 0 };
      sum.count += r.count;
      sum.last = Math.max(sum.last, r.day);
      sums.set(key, sum);
    }
    return [...sums.values()].sort((a, b) => b.count - a.count || b.last - a.last);
  });
</script>

<Card title="Woher die Abweisungen kommen">
  {#snippet actions()}{#if !end}<RangeChoice ranges={offered} bind:range />{/if}{/snippet}
  <p class="mb-2 text-sm text-muted-foreground">
    Website und Formular nennt der Absender selbst, sie können gefälscht sein. Ein Formular erscheint mit Namen, wenn im Einbau-Code <code class="whitespace-nowrap">data-form="…"</code> steht.
  </p>
  {#if load.error}
    <div class="mb-3"><LoadError message={load.error} retry={() => load.reload()} /></div>
  {/if}
  {#if !load.data}
    {#if !load.error}<Skeleton rows={2} height="h-12" />{/if}
  {:else if rows.length === 0}
    <p class="text-muted-foreground">In diesem Zeitraum ist keine Abweisung aufgeschlüsselt.</p>
  {:else}
    <ul>
      {#each all ? rows : rows.slice(0, 10) as r (r.key)}
        <li class="grid grid-cols-[1fr_auto] gap-x-3 border-b-[1.5px] border-hairline py-3">
          <span class="min-w-0 font-medium break-all">{website(r.hostname)}{#if r.form}<span class="font-normal text-muted-foreground">{' · '}{form(r.form)}</span>{/if}</span>
          <strong class="tabular-nums">{number(r.count)}<span class="sr-only">{' '}mal</span></strong>
          <span class="col-span-2 text-sm text-muted-foreground">{load.data.names[r.reason]?.text_de ?? 'Unbekannter Grund'} · {steps[r.step]} · zuletzt am {day(r.last)}</span>
        </li>
      {/each}
    </ul>
    {#if rows.length > 10 && !all}
      <Button variant="outline" class="mt-3" onclick={() => (all = true)}>Alle {number(rows.length)} anzeigen</Button>
    {/if}
  {/if}
</Card>
