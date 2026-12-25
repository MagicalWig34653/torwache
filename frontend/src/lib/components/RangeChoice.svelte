<script lang="ts">
  import { marker } from '$lib/motion';
  import type { Range } from '$lib/stats';
  let { ranges, range = $bindable() }: { ranges: Range[]; range: Range } = $props();
</script>

<div role="group" aria-label="Zeitraum" use:marker class="segmented relative isolate grid w-full auto-cols-auto grid-flow-col shadow-[inset_0_0_0_1.5px_var(--line)] sm:w-auto">
  {#each ranges as r}
    <button type="button" aria-pressed={range === r} onclick={() => (range = r)} class="min-h-11 px-2 text-sm whitespace-nowrap sm:px-3.5 transition-colors duration-200 {range === r ? 'text-primary-foreground' : 'hover:bg-wash'}">{r.label}</button>
  {/each}
</div>
