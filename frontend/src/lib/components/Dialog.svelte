<script lang="ts">
  import type { Snippet } from 'svelte';
  import { slideOut } from '$lib/motion';
  let { title, close, children }: { title: string; close: () => void; children: Snippet } = $props();
  let box: HTMLDialogElement;
  let leaving = false;
  let opener: HTMLElement | null = null;
  const openedOn = location.pathname;
  $effect(() => {
    opener = document.activeElement as HTMLElement | null;
    box.showModal();
  });
  const id = $props.id();
</script>

<dialog bind:this={box} aria-labelledby={id} out:slideOut|global
  // while it leaves it is no longer there for anyone
  onoutrostart={() => ((box.inert = true), box.setAttribute('aria-hidden', 'true'))}
  // closed properly, the keyboard goes back to where it came from; a new page takes the focus itself
  onoutroend={() => ((leaving = true), box.close(), location.pathname === openedOn && opener?.focus())}
  oncancel={(e) => (e.preventDefault(), close())}
  // Chromium closes anyway after repeated Esc; what is still meant to be open opens again
  onclose={() => !leaving && box.isConnected && box.showModal()}>
  <h2 {id} class="mb-4">{title}</h2>
  {@render children()}
</dialog>
