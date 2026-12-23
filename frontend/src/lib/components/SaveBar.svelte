<script lang="ts">
  import { Button } from '$lib/components/ui/button';
  import type { Draft } from '$lib/draft.svelte';
  let { draft, lines, note, save }: { draft: Draft; lines: string[]; note: string; save: () => void } = $props();
</script>

{#if draft.dirty}
  <div class="sticky bottom-16 mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-passed bg-card p-4 md:bottom-3" role="region" aria-label="Ungespeicherte Änderungen">
    <div class="min-w-0" aria-live="polite">
      {#if draft.error}
        <p role="alert" class="text-destructive">{draft.error}</p>
      {:else}
        <p class="font-semibold break-words">{lines.length === 0 ? 'Nichts anders als vorher' : `${lines.length === 1 ? '1 Änderung' : `${lines.length} Änderungen`}: ${lines.join('; ')}.`}</p>
        <p class="text-sm">{note}</p>
      {/if}
    </div>
    <div class="ml-auto flex gap-2">
      <Button variant="outline" onclick={() => draft.discard()}>Verwerfen</Button>
      <Button disabled={draft.busy || !!draft.error || !draft.preview} onclick={save}>Speichern</Button>
    </div>
  </div>
{/if}
