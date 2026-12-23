<script lang="ts">
  import { Button } from '$lib/components/ui/button';
  import Dialog from './Dialog.svelte';
  let { title, text, action, run, close }: { title: string; text: string; action: string; run: () => Promise<unknown>; close: () => void } = $props();
  let busy = $state(false);
  let error = $state('');

  async function yes() {
    busy = true;
    error = '';
    try {
      await run();
      close();
    } catch (e) {
      error = (e as Error).message;
      busy = false;
    }
  }
</script>

<Dialog {title} {close}>
  <p class="mb-4 text-muted-foreground">{text}</p>
  {#if error}<p role="alert" class="mb-3 text-destructive">{error}</p>{/if}
  <div class="flex flex-wrap justify-end gap-2">
    <Button variant="outline" onclick={close}>Abbrechen</Button>
    <Button variant="destructive" disabled={busy} onclick={yes}>{action}</Button>
  </div>
</Dialog>
