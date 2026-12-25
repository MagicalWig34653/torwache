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
  class="relative h-[30px] w-[52px] shrink-0 border-2 border-input transition-colors duration-200 after:absolute after:-inset-x-0 after:-inset-y-[9px] disabled:opacity-40 {checked ? 'bg-primary' : ''}"
>
  <span class="absolute top-[3px] left-[3px] size-5 transition-transform duration-200 {checked ? 'translate-x-[22px] bg-primary-foreground' : 'bg-primary'}"></span>
</button>
