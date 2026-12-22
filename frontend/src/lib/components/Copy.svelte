<script lang="ts">
  import { Button } from '$lib/components/ui/button';
  let { value, label, multiline = false }: { value: string; label: string; multiline?: boolean } = $props();
  let copied = $state(false);
  const id = $props.id();

  async function copy() {
    await navigator.clipboard.writeText(value);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<div class="mb-3">
  <p {id} class="mb-1 text-sm font-medium">{label}</p>
  <div class="flex items-start gap-2">
    <pre aria-labelledby={id} data-testid="copy-value" class="min-w-0 flex-1 overflow-x-auto rounded-lg border border-border bg-muted p-2 text-sm {multiline ? '' : 'break-all whitespace-pre-wrap'}">{value}</pre>
    <Button variant="outline" onclick={copy}>{copied ? 'Kopiert' : 'Kopieren'}</Button>
  </div>
</div>
