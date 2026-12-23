<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title = '', actions, children, tone = 'plain' }: { title?: string; actions?: Snippet; children: Snippet; tone?: 'plain' | 'danger' } = $props();
</script>

<section class="rounded-xl border bg-card p-4 sm:p-6 {tone === 'danger' ? 'border-destructive' : 'border-border'}">
  {#if title || actions}
    <div class="mb-3 flex flex-wrap items-center justify-between gap-3">
      <h2 class="text-base font-semibold">{title}</h2>
      {@render actions?.()}
    </div>
  {/if}
  {@render children()}
</section>
