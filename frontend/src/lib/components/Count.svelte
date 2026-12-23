<script lang="ts">
  import { prefersReducedMotion, Tween } from 'svelte/motion';
  import { cubicInOut } from 'svelte/easing';
  import { number } from '$lib/format';

  /** A figure that counts along when the time range changes. */
  let { value }: { value: number } = $props();
  const shown = Tween.of(() => value, { duration: () => (prefersReducedMotion.current ? 0 : 320), easing: cubicInOut });
</script>

{number(Math.round(shown.current))}
