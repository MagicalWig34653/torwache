<script lang="ts">
  import { drawSeal, seedOf, type SealState } from '$lib/seal';

  /** Decoration only: the state is always written next to it. */
  let { name, state: shown = 'ok', size = 'size-12' }: { name: string; state?: SealState; size?: string } = $props();
  let canvas: HTMLCanvasElement;

  $effect(() => {
    const seed = seedOf(name);
    const now = shown;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches || now === 'off';
    let frame = 0;
    let from = 0;
    let done = still;
    // the lines grow once when the seal appears or changes; after that nothing runs
    const step = (time: number) => {
      from ||= time;
      const part = Math.min(1, (time - from) / 900);
      drawSeal(canvas, seed, now, 1 - (1 - part) ** 2);
      if (part < 1) frame = requestAnimationFrame(step);
      else done = true;
    };
    const redraw = () => done && drawSeal(canvas, seed, now);
    if (still) redraw();
    else frame = requestAnimationFrame(step);
    const theme = matchMedia('(prefers-color-scheme: dark)');
    theme.addEventListener('change', redraw);
    const sizes = new ResizeObserver(redraw);
    sizes.observe(canvas);
    return () => {
      cancelAnimationFrame(frame);
      theme.removeEventListener('change', redraw);
      sizes.disconnect();
    };
  });
</script>

<canvas bind:this={canvas} data-state={shown} aria-hidden="true" class="block shrink-0 {size}"></canvas>
