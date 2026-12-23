<script lang="ts">
  import { stateNames } from '$lib/settings';
  let { state }: { state: string } = $props();
  const tones: Record<string, string> = {
    good: 'text-success',
    warn: 'text-warning',
    bad: 'text-destructive',
    quiet: 'text-muted-foreground',
  };
  const [text, tone] = $derived(stateNames[state] ?? ['Unbekannt', 'quiet']);
</script>

<span class="inline-block {tones[tone]}">{text}</span>
