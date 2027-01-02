<script lang="ts">
  import { isNetwork } from '$lib/network';
  import { guardLeaving } from '$lib/router.svelte';
  import { checks, merge, type Check } from '$lib/settings';
  import { Button } from '$lib/components/ui/button';
  import { Input } from '$lib/components/ui/input';
  import { close, drawIn, move } from '$lib/motion';
  import { flip } from 'svelte/animate';

  /** The table of all checks. `shown` are the values with the draft applied (from a dry run). */
  let {
    shown,
    draft,
    edit,
    origin,
    error = '',
    previewFailed,
  }: {
    shown: any;
    draft: any;
    edit: (patch: any) => void;
    /** 'way': own or default value; 'defaults': own or built-in. */
    origin: 'way' | 'defaults';
    /** What the server said about the draft. */
    error?: string;
    previewFailed: boolean;
  } = $props();

  const mine = $derived(origin === 'way' ? 'integration' : 'defaults');
  const changed = (check: Check) => {
    const touches = (part: any, of: any): boolean =>
      Object.keys(part).some((k) => of && k in of && (part[k] === null || touches(part[k], of[k])));
    return touches(check.reset, draft);
  };
  const exemptChanged = $derived('exempt_ips' in draft);
  const exemptWrong = $derived(exemptChanged && /Netz/.test(error));
  const networks = $derived((draft.exempt_ips ?? shown.exempt_ips.value) as string[]);

  let network = $state('');
  let refused = $state(false);
  // typed but not added is lost on leaving, too
  $effect(() => guardLeaving(() => network.trim() !== ''));
  function addNetwork(e: SubmitEvent) {
    e.preventDefault();
    const value = network.trim();
    refused = value !== '' && !isNetwork(value);
    if (refused) return;
    if (value && !networks.includes(value)) edit({ exempt_ips: [...networks, value] });
    network = '';
  }
</script>

{#snippet source(own: boolean, isChanged: boolean, label: string, reset: any)}
  <span class="text-sm">
    {#if isChanged}
      <strong class="text-link">{previewFailed ? 'Vorschau nicht verfügbar' : 'Geändert, nicht gespeichert'}</strong>
    {:else if own}
      <strong class="text-link">Eigener Wert</strong> ·
      <button type="button" class="lk min-h-11 text-link" aria-label="{label} zurücksetzen" onclick={() => edit(reset)}>Zurücksetzen</button>
    {:else}
      <span class="text-muted-foreground">{origin === 'way' ? 'Standardwert' : 'Voreinstellung'}</span>
    {/if}
  </span>
{/snippet}

<ul>
  {#each checks as check (check.key)}
    <li class="grid gap-2 border-b-[1.5px] border-hairline py-3 lg:grid-cols-[3fr_2fr_1.5fr] lg:items-center">
      <div>
        <label for="check-{check.key}" class="font-medium">{check.label}</label>
        {#if check.help(shown)}<p class="text-sm text-muted-foreground">{check.help(shown)}</p>{/if}
      </div>
      <select
        id="check-{check.key}"
        value={check.current(shown)}
        onchange={(e) => edit(check.options(shown).find((o) => o.id === e.currentTarget.value)!.patch)}
        class="w-full md:max-w-60"
      >
        {#each check.options(shown) as o (o.id)}<option value={o.id} selected={o.id === check.current(shown)}>{o.label}</option>{/each}
      </select>
      {@render source(check.settled(shown).some((s) => s.from === mine), changed(check), check.label, check.reset)}
    </li>
  {/each}
  <li class="grid gap-2 py-3 lg:grid-cols-[3fr_2fr_1.5fr] lg:items-center">
    <div>
      <p class="font-medium">Ausnahmen (eigene Netze)</p>
      <p class="text-sm text-muted-foreground">Adressen oder Netze, die nie erschwert werden, z. B. das Büro.</p>
    </div>
    <div>
      <ul class="mb-2 flex flex-wrap gap-2">
        {#each shown.exempt_ips.value as n (n)}
          <li animate:flip={move} in:drawIn out:close class="flex items-center gap-1 border-[1.5px] border-input py-1 pr-1 pl-3 text-sm break-all">
            {n}
            <button type="button" class="relative size-7 after:absolute after:-inset-2" aria-label="{n} entfernen" onclick={() => edit({ exempt_ips: networks.filter((x) => x !== n) })}>×</button>
          </li>
        {/each}
        {#if !shown.exempt_ips.value.length}<li class="text-sm text-muted-foreground">keine</li>{/if}
      </ul>
      <form class="flex flex-wrap gap-2" onsubmit={addNetwork}>
        <Input class="w-auto min-w-40 flex-1" aria-label="Adresse oder Netz" aria-invalid={refused || exemptWrong || undefined} aria-describedby={refused || exemptWrong ? 'exempt-error' : undefined} oninput={() => (refused = false)} placeholder="198.51.100.0/24" bind:value={network} />
        <Button variant="outline" type="submit">Hinzufügen</Button>
      </form>
      {#if refused}<p id="exempt-error" role="alert" class="mt-1 text-sm text-destructive">Das ist keine gültige Adresse und kein gültiges Netz, z. B. 198.51.100.0/24.</p>
      {:else if exemptWrong}<p id="exempt-error" class="mt-1 text-sm text-destructive">{error}</p>{/if}
    </div>
    {@render source(shown.exempt_ips.from === mine, exemptChanged, 'Ausnahmen', { exempt_ips: null })}
  </li>
</ul>
<p class="mt-3 text-sm text-muted-foreground">Zählen: Treffer erscheinen nur in der Statistik. Erschweren: Die Aufgabe dauert für diesen Besucher etwas länger. Abweisen kann nur die „Mindestzeit“.</p>
