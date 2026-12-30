<script lang="ts">
  let { rows = 3, height = 'h-24', overview = false, label = 'Wird geladen' }: {
    rows?: number; height?: string; overview?: boolean; label?: string;
  } = $props();
  let shown = $state(false);
  // fast answers need no placeholder
  $effect(() => {
    const timer = setTimeout(() => (shown = true), 200);
    return () => clearTimeout(timer);
  });
</script>

<div role="status" data-testid="loading">
  <span class="sr-only">{label}</span>
  {#if shown && overview}
    <!-- in the shape of what comes: four tiles, the chart, the rows -->
    <div class="grid gap-4" aria-hidden="true">
      <div class="grid grid-cols-2 gap-px lg:grid-cols-4">
        {#each Array(4) as _}<div class="skeleton h-24" data-testid="skeleton-tile"></div>{/each}
      </div>
      <div class="skeleton h-48"></div>
      <div class="grid gap-2">
        {#each Array(3) as _}<div class="skeleton h-12"></div>{/each}
      </div>
    </div>
  {:else if shown}
    <div class="grid gap-4" aria-hidden="true">
      {#each Array(rows) as _}<div class="skeleton {height}"></div>{/each}
    </div>
  {/if}
</div>
