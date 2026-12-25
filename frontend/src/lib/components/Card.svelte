<script lang="ts">
  import type { Snippet } from 'svelte';
  const heading = $props.id();
  let { title = '', actions, children, tone = 'plain' }: { title?: string; actions?: Snippet; children: Snippet; tone?: 'plain' | 'danger' | 'panel' } = $props();
</script>

<section aria-labelledby={title ? heading : undefined} class={tone === 'danger' ? 'border-[1.5px] border-destructive p-4 sm:p-6' : tone === 'panel' ? 'frame p-5 sm:p-7' : 'min-w-0 py-2'}>
  {#if title || actions}
    <div class="mb-3 flex flex-wrap items-center justify-between gap-3">
      <h2 id={heading}>{title}</h2>
      {@render actions?.()}
    </div>
  {/if}
  {@render children()}
</section>
