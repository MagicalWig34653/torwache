<script lang="ts">
  import { calm, fly } from '$lib/motion';
  import { drawSeal, seedOf, type SealState } from '$lib/seal';

  /** Decoration only: the state is always written next to it. `travel` names a seal that moves between pages. */
  let { name, state: shown = 'ok', size = 'size-12', travel }: { name: string; state?: SealState; size?: string; travel?: string } = $props();
  let canvas: HTMLCanvasElement;
  let before: SealState | null = null;

  $effect(() => {
    const seed = seedOf(name);
    const now = shown;
    const was = before;
    before = now;
    const flew = was === null && !!travel && fly(canvas, travel);
    const openOf = (s: SealState) => (s === 'ok' ? 0 : 1);
    // what happens on the way from the state before to this one; nothing runs afterwards
    let duration = 900;
    let paint = (part: number) => drawSeal(canvas, seed, now, 1 - (1 - part) ** 2);
    if (was && was !== 'off' && now === 'off') {
      duration = 480; // the lines run back
      paint = (part) => (part < 1 ? drawSeal(canvas, seed, was, 1 - part) : drawSeal(canvas, seed, now));
    } else if (was && was !== 'off' && now !== 'off') {
      duration = now === 'bad' ? 540 : now === 'ok' ? 900 : 480; // tears, grows closed or opens
      paint = (part) => drawSeal(canvas, seed, now, 1, openOf(was) + (openOf(now) - openOf(was)) * (part * part * (3 - 2 * part)));
    }
    const still = calm() || flew || was === now || (was === null && now === 'off');
    let frame = 0;
    let from = 0;
    let done = still;
    const step = (time: number) => {
      from ||= time;
      const part = Math.min(1, (time - from) / duration);
      paint(part);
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

<canvas bind:this={canvas} data-state={shown} data-fly={travel} aria-hidden="true" class="seal block shrink-0 {size}"></canvas>
