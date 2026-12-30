<script lang="ts">
  import { Button } from '$lib/components/ui/button';
  import type { Draft } from '$lib/draft.svelte';
  import { roll } from '$lib/motion';
  import Skeleton from './Skeleton.svelte';
  let { draft, lines, note, save }: { draft: Draft; lines: string[]; note: string; save: () => void } = $props();
</script>

{#if draft.dirty}
  <div in:roll out:roll={{ duration: 200 }} class="savebar sticky bottom-[calc(4rem+env(safe-area-inset-bottom))] z-10 mt-6 flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 md:bottom-[max(0.75rem,env(safe-area-inset-bottom))]" role="region" aria-label="Ungespeicherte Änderungen">
    <div class="min-w-0" aria-live="polite">
      {#if draft.checking}
        <Skeleton rows={1} height="h-4 w-44 max-w-full" label="Vorschau wird geladen" />
      {:else if draft.error}
        <p role="alert">{draft.error}</p>
      {/if}
      {#if !draft.checking && (!draft.error || draft.retry)}
        <p class="font-semibold break-words">{lines.length === 0 ? 'Nichts anders als vorher' : `${lines.length === 1 ? '1 Änderung' : `${lines.length} Änderungen`}: ${lines.join('; ')}.`}</p>
        <p class="text-sm">{note}</p>
      {/if}
    </div>
    <div class="ml-auto flex gap-2">
      <Button variant="outline" class="text-primary-foreground hover:bg-transparent" onclick={() => draft.discard()}>Verwerfen</Button>
      <!-- one button for both, so that the keyboard stays on it -->
      <Button class="bg-card text-foreground hover:bg-background disabled:bg-transparent disabled:text-primary-foreground disabled:shadow-[inset_0_0_0_1.5px_currentColor] disabled:[border-style:dashed]" work={draft.work.state} disabled={draft.checking || draft.busy || (!draft.unchecked && ((!draft.retry && !!draft.error) || !draft.preview))} onclick={() => (draft.unchecked ? draft.edit({}) : save())}>{draft.unchecked ? 'Erneut versuchen' : 'Speichern'}</Button>
    </div>
  </div>
{/if}
