<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, close, children }: { title: string; close: () => void; children: Snippet } = $props();
  let box: HTMLDialogElement;
  $effect(() => box.showModal());
  const id = $props.id();
</script>

<dialog bind:this={box} aria-labelledby={id} oncancel={(e) => (e.preventDefault(), close())}
  // Chromium closes anyway after repeated Esc; what is still meant to be open opens again
  onclose={() => box.isConnected && box.showModal()}>
  <h2 {id} class="mb-3 text-lg font-semibold">{title}</h2>
  {@render children()}
</dialog>
