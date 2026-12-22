<script lang="ts">
  import { Button } from '$lib/components/ui/button';
  let { message, retry }: { message: string; retry: () => void } = $props();
</script>

<div role="alert" class="rounded-xl border border-destructive p-4">
  <p class="font-medium">Die Daten konnten nicht geladen werden.</p>
  <p class="mb-3 text-muted-foreground">{message}</p>
  <Button variant="outline" onclick={retry}>Erneut versuchen</Button>
</div>
