<script lang="ts">
  let { checked, label, disabled = false, change }: { checked: boolean; label: string; disabled?: boolean; change: (on: boolean) => void } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => change(!checked)}
  class="relative h-7 w-12 shrink-0 rounded-full transition-colors disabled:opacity-50 {checked ? 'bg-passed' : 'bg-input'}"
>
  <span class="absolute top-1 left-1 size-5 rounded-full bg-white transition-transform {checked ? 'translate-x-5' : ''}"></span>
</button>
