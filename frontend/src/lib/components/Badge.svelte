<script lang="ts">
  import { stateNames } from '$lib/settings';
  let { state }: { state: string } = $props();
  const tones: Record<string, string> = {
    good: 'bg-success-bg text-success',
    warn: 'bg-warning-bg text-warning',
    bad: 'border border-destructive text-destructive',
    quiet: 'bg-muted text-muted-foreground border border-border',
  };
  const [text, tone] = $derived(stateNames[state] ?? ['Unbekannt', 'quiet']);
</script>

<span class="inline-block rounded-full px-2.5 py-0.5 text-sm font-medium whitespace-nowrap {tones[tone]}">{text}</span>
