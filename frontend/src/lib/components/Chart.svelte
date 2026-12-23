<script lang="ts">
  import { number } from '$lib/format';
  /** Stacked bars: passed below, rejected above. */
  let { bars }: { bars: { label: string; full: string; passed: number; rejected: number }[] } = $props();
  const top = $derived(Math.max(1, ...bars.map((b) => b.passed + b.rejected)));
  const step = $derived(Math.ceil(bars.length / 7));
</script>

<figure class="m-0">
  <div class="flex h-36 items-end gap-0.5 sm:gap-1" role="img" aria-label="Verlauf: {number(bars.reduce((a, b) => a + b.passed, 0))} bestanden, {number(bars.reduce((a, b) => a + b.rejected, 0))} abgewiesen">
    {#each bars as b}
      <div class="flex h-full min-w-0 flex-1 flex-col justify-end gap-px" title="{b.full}: {number(b.passed)} bestanden, {number(b.rejected)} abgewiesen">
        {#if b.rejected}<div class="rounded-t-sm bg-rejected" style="height:max(2px, {(b.rejected / top) * 100}%)"></div>{/if}
        <div class="rounded-sm bg-passed" style="height:{(b.passed / top) * 100}%"></div>
        {#if !b.passed && !b.rejected}<div class="h-px bg-border"></div>{/if}
      </div>
    {/each}
  </div>
  <div class="mt-1 flex gap-0.5 text-xs text-muted-foreground sm:gap-1" aria-hidden="true">
    {#each bars as b, i}<span class="min-w-0 flex-1 overflow-visible text-center whitespace-nowrap">{i % step === 0 ? b.label : ''}</span>{/each}
  </div>
  <figcaption class="mt-3 flex gap-4 text-sm text-muted-foreground">
    <span class="flex items-center gap-1.5"><span class="size-3 rounded-sm bg-passed"></span>Bestanden</span>
    <span class="flex items-center gap-1.5"><span class="size-3 rounded-sm bg-rejected"></span>Abgewiesen</span>
  </figcaption>
</figure>
