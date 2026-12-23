<script lang="ts">
  import { number } from '$lib/format';
  import { prefersReducedMotion, Tween } from 'svelte/motion';
  import { cubicInOut } from 'svelte/easing';
  /** A bundle of lines: many lines apart mean much traffic, red tears are rejections. */
  let { bars }: { bars: { label: string; full: string; passed: number; rejected: number }[] } = $props();
  const W = 700;
  const H = 240;
  const mid = H / 2;
  const top = $derived(Math.max(1, ...bars.map((b) => Math.max(b.passed, b.rejected))));
  const column = $derived(W / Math.max(1, bars.length));
  const step = $derived(Math.ceil(bars.length / 7));

  // smooth height between the columns
  function at(v: number) {
    const i = Math.max(0, Math.min(bars.length - 1.001, v * bars.length - 0.5));
    const k = i | 0;
    const f = i - k;
    const s = f * f * (3 - 2 * f);
    return (bars[k].passed * (1 - s) + bars[Math.min(bars.length - 1, k + 1)].passed * s) / top;
  }

  const STEPS = Array.from({ length: W / 4 + 1 }, (_, i) => i * 4);
  // the line bundle is drawn round into its new shape when the time range changes
  const shape = Tween.of(() => STEPS.map((px) => (bars.length ? at(px / W) : 0)), {
    duration: () => (prefersReducedMotion.current ? 0 : 320),
    easing: cubicInOut,
  });
  // tapping or pointing at a column says its figures, also without a mouse
  let picked = $state<number | null>(null);
  const read = $derived(picked === null ? null : bars[picked]);
  $effect(() => {
    bars; // another time range: the column picked before means something else now
    picked = null;
  });

  const lines = $derived(
    bars.length
      ? Array.from({ length: 34 }, (_, k) => {
          const q = (k / 33) * 2 - 1;
          let d = '';
          for (const [i, px] of STEPS.entries()) {
            const a = shape.current[i] * (mid - 14);
            const y = mid + a * q * (0.86 + 0.14 * Math.sin(px * 0.05 + k * 0.5)) + 3 * Math.sin(px * 0.09 + k * 0.8);
            d += `${px ? 'L' : 'M'}${px} ${y.toFixed(1)}`;
          }
          return { d, accent: k % 4 === 0 };
        })
      : [],
  );

  const noise = (n: number) => n - Math.floor(n);
  const tears = $derived(
    bars.map((bar, i) => {
      if (!bar.rejected) return '';
      const count = Math.max(2, Math.min(26, bar.rejected));
      const height = (0.2 + (0.8 * bar.rejected) / top) * (mid - 4);
      let d = '';
      for (let k = 0; k < count; k++) {
        const u = noise(Math.sin(k * 91.7 + i * 47.3) * 43758.5);
        const v = noise(Math.sin(k * 13.1 + i * 7.7) * 9758.5);
        const x = column * (i + 0.5) + (u - 0.5) * column * 0.6;
        d += `M${x} ${mid - height * (0.3 + 0.7 * v)}L${x + (v - 0.5) * 16} ${mid - height * 0.1}L${x + (u - 0.5) * 20} ${mid + height * (0.3 + 0.7 * u)}`;
      }
      return d;
    }),
  );
</script>

<figure class="m-0">
  <p class="min-h-6 text-sm tabular-nums" data-testid="readout">{read ? `${read.full}: ${number(read.passed)} bestanden, ${number(read.rejected)} abgewiesen` : ''}</p>
  <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" class="block h-44 w-full overflow-visible sm:h-56" role="img" aria-label="Verlauf: {number(bars.reduce((a, b) => a + b.passed, 0))} bestanden, {number(bars.reduce((a, b) => a + b.rejected, 0))} abgewiesen">
    <path d="M0 {mid}H{W}" class="stroke-hairline" vector-effect="non-scaling-stroke" />
    <g fill="none" stroke-width="0.8" opacity="0.8">
      {#each lines as line}<path d={line.d} class={line.accent ? 'stroke-(--accent-hover)' : 'stroke-foreground'} vector-effect="non-scaling-stroke" />{/each}
    </g>
    {#each bars as b, i}
      <!-- the figures are also in the label of the chart -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <g onpointerenter={() => (picked = i)} onpointerleave={(e) => e.pointerType === 'mouse' && (picked = null)} onclick={() => (picked = i)}>
        <title>{b.full}: {number(b.passed)} bestanden, {number(b.rejected)} abgewiesen</title>
        <rect x={column * i} y="0" width={column} height={H} class="fill-transparent hover:fill-wash" />
        {#if tears[i]}<path d={tears[i]} fill="none" stroke-width="1.1" class="tears stroke-rejected" vector-effect="non-scaling-stroke" />{/if}
      </g>
    {/each}
  </svg>
  <div class="mt-1 flex text-xs text-muted-foreground" aria-hidden="true">
    {#each bars as b, i}<span class="min-w-0 flex-1 overflow-visible text-center whitespace-nowrap">{i % step === 0 ? b.label : ''}</span>{/each}
  </div>
  <figcaption class="mt-3 text-sm text-muted-foreground">Linien: bestanden. Rote Risse: abgewiesen.</figcaption>
</figure>
