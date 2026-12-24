<script lang="ts">
  import { cn, type WithElementRef } from '$lib/utils.js';
  import { tear } from '$lib/motion';
  import type {
    HTMLInputAttributes,
    HTMLInputTypeAttribute,
  } from 'svelte/elements';

  type InputType = Exclude<HTMLInputTypeAttribute, 'file'>;

  type Props = WithElementRef<
    Omit<HTMLInputAttributes, 'type'> &
      (
        | { type: 'file'; files?: FileList }
        | { type?: InputType; files?: undefined }
      )
  >;

  let {
    ref = $bindable(null),
    value = $bindable(),
    type,
    files = $bindable(),
    class: className,
    'data-slot': dataSlot = 'input',
    ...restProps
  }: Props = $props();

  // a wrong value breaks the frame, a corrected one gets a tick
  function refused(e: Event) {
    const field = e.currentTarget as HTMLInputElement;
    field.setAttribute('aria-invalid', 'true');
    field.dataset.refused = '';
    delete field.dataset.ok;
    tear(field);
  }
  function corrected(e: Event) {
    const field = e.currentTarget as HTMLInputElement;
    // only for what the browser refused: a mark set from outside (the server's answer) stays
    if (!('refused' in field.dataset) || !field.validity.valid) return;
    delete field.dataset.refused;
    field.removeAttribute('aria-invalid');
    field.dataset.ok = '';
  }
</script>

{#if type === 'file'}
  <input
    bind:this={ref}
    data-slot={dataSlot}
    class={cn(
      'dark:bg-input/30 border-input focus-visible:border-ring focus-visible:ring-ring/50 aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40 aria-invalid:border-destructive dark:aria-invalid:border-destructive/50 disabled:bg-input/50 dark:disabled:bg-input/80 h-8 rounded-lg border bg-transparent px-2.5 py-1 text-base transition-colors file:h-6 file:text-sm file:font-medium focus-visible:ring-3 aria-invalid:ring-3 md:text-sm w-full min-w-0 outline-none file:inline-flex file:border-0 file:bg-transparent file:text-foreground placeholder:text-muted-foreground disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50',
      className,
    )}
    type="file"
    bind:files
    bind:value
    {...restProps}
  />
{:else}
  <input
    bind:this={ref}
    data-slot={dataSlot}
    class={cn(
      'border-input h-11 border-[1.5px] bg-card px-3 py-1 text-base w-full min-w-0 text-foreground placeholder:text-muted-foreground focus-visible:shadow-[inset_0_-3px_var(--text)] aria-invalid:border-destructive aria-invalid:border-dashed disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50',
      className,
    )}
    {type}
    bind:value
    oninvalid={refused}
    oninput={corrected}
    {...restProps}
  />
{/if}
