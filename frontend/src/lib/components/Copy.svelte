<script lang="ts">
  import { Button } from '$lib/components/ui/button';
  let { value, label, multiline = false }: { value: string; label: string; multiline?: boolean } = $props();
  let copied = $state(false);
  let failed = $state(false);
  const id = $props.id();

  async function copy() {
    failed = false;
    try {
      await navigator.clipboard.writeText(value);
    } catch {
      failed = true;
      return;
    }
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<div class="mb-3">
  <p {id} class="mb-1 text-sm font-medium">{label}</p>
  <!-- code gets the whole width of a phone, the button goes below it -->
  <div class="flex gap-2 {multiline ? 'flex-col items-end sm:flex-row sm:items-start' : 'items-start'}">
    <pre aria-labelledby={id} data-testid="copy-value" class="min-w-0 flex-1 self-stretch bg-background p-3 text-sm whitespace-pre-wrap {multiline ? '[overflow-wrap:anywhere]' : 'break-all'}">{value}</pre>
    <Button variant="outline" aria-describedby={id} onclick={copy}><span aria-live="polite">{copied ? 'Kopiert' : 'Kopieren'}</span></Button>
  </div>
  {#if failed}<p role="alert" class="mt-1 text-sm text-destructive">Kopieren ging nicht. Markiere den Text und kopiere ihn von Hand.</p>{/if}
</div>
