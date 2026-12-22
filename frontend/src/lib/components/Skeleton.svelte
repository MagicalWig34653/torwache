<script lang="ts">
  let { rows = 3, height = 'h-24' }: { rows?: number; height?: string } = $props();
  let shown = $state(false);
  // fast answers need no placeholder
  $effect(() => {
    const timer = setTimeout(() => (shown = true), 200);
    return () => clearTimeout(timer);
  });
</script>

<div role="status" data-testid="loading">
  <span class="sr-only">Wird geladen</span>
  {#if shown}
    <div class="grid gap-4" aria-hidden="true">
      {#each Array(rows) as _}<div class="skeleton {height}"></div>{/each}
    </div>
  {/if}
</div>
