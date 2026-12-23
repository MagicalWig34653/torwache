<script lang="ts">
  import type { Snippet } from 'svelte';
  import { slideOut } from '$lib/motion';
  let { title, close, children }: { title: string; close: () => void; children: Snippet } = $props();
  let box: HTMLDialogElement;
  $effect(() => box.showModal());
  const id = $props.id();
</script>

<dialog bind:this={box} aria-labelledby={id} out:slideOut|global
  // while it leaves it is no longer there for anyone
  onoutrostart={() => ((box.inert = true), box.setAttribute('aria-hidden', 'true'))}
  oncancel={(e) => (e.preventDefault(), close())}
  // Chromium closes anyway after repeated Esc; what is still meant to be open opens again
  onclose={() => box.isConnected && box.showModal()}>
  <h2 {id} class="mb-4">{title}</h2>
  {@render children()}
</dialog>
