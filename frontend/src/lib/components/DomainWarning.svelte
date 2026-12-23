<script lang="ts">
  import { link } from '$lib/router.svelte';

  let { ownHost }: { ownHost: string | null } = $props();
</script>

<p class="mb-4 border-[1.5px] border-destructive p-4 text-destructive">
  <strong>Keine eingetragene Domain ist aktiv.</strong>
  {ownHost ? `Formulare bekommen die Prüfung nur noch unter ${ownHost}.` : 'Formulare bekommen die Prüfung gerade nicht.'}
  <a href="/domains" use:link class="ml-1 font-semibold underline">Zu den Domains</a>
</p>
