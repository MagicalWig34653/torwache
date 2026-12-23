<script lang="ts">
  import { when } from '$lib/format';
  let { changes, empty }: { changes: { id: number; time: number; actor: string; text: string }[]; empty: string } = $props();
  const who = (actor: string) =>
    ({ 'admin token': 'Verwaltungsschlüssel', 'start-up': 'beim Start', operator: 'Betrieb (Server)' })[actor] ?? actor;
</script>

{#if changes.length}
  <ul>
    {#each changes as c (c.id)}
      <li class="grid grid-cols-[1fr_auto] gap-x-4 border-b border-border py-2 last:border-0 sm:grid-cols-[8rem_1fr_auto]">
        <span class="text-sm text-muted-foreground sm:text-base">{when(c.time)}</span>
        <span class="order-3 col-span-2 break-words sm:order-none sm:col-span-1">{c.text}</span>
        <span class="text-right text-sm text-muted-foreground sm:text-base">{who(c.actor)}</span>
      </li>
    {/each}
  </ul>
{:else}
  <p class="text-muted-foreground">{empty}</p>
{/if}
