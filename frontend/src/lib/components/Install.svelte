<script lang="ts">
  import { ApiError, api } from '$lib/api';
  import { Load } from '$lib/load.svelte';
  import Copy from './Copy.svelte';
  import LoadError from './LoadError.svelte';
  import Skeleton from './Skeleton.svelte';

  type Embed = {
    domains: string[];
    address: string;
    placeholder: boolean;
    sitekey: string;
    html: string;
    verify_url: string;
  };

  let { name, sitekey }: { name: string; sitekey: string } = $props();
  let domain = $state('');
  const addressId = $props.id();
  const load = new Load(async () => {
    const query = domain ? `?${new URLSearchParams({ domain })}` : '';
    try {
      const code = await api<Embed>('GET', `/admin/v1/integrations/${encodeURIComponent(name)}/embed${query}`);
      return { domains: code.domains, code };
    } catch (e) {
      const domains = e instanceof ApiError && e.status === 400 ? e.data?.domains : undefined;
      if (Array.isArray(domains) && domains.every((name) => typeof name === 'string')) {
        return { domains, code: null };
      }
      throw e;
    }
  });
  load.reload();
</script>

<Copy label="Kennung für die Website (öffentlich)" value={load.data?.code?.sitekey ?? sitekey} />
{#if load.data && load.data.domains.length > 1}
  <div class="mb-3">
    <label for={addressId} class="mb-1 block text-sm font-medium">Adresse für das Formular</label>
    <select id={addressId} class="w-full" value={domain} onchange={(e) => {
      domain = e.currentTarget.value;
      load.reload();
    }}>
      <option value="" disabled>Adresse auswählen</option>
      {#each load.data.domains as option (option)}
        <option value={option}>{option}</option>
      {/each}
    </select>
  </div>
{/if}
{#if load.loading}
  <div class="mb-3"><Skeleton rows={1} label="Einbau-Code wird geladen" /></div>
{:else if load.error}
  <div class="mb-3"><LoadError message={load.error} retry={() => load.reload()} /></div>
{:else if load.data?.code}
  {@const code = load.data.code}
  {#if code.placeholder}
    <p class="mb-3 text-sm text-muted-foreground">Ersetze die Platzhalteradresse durch die öffentliche Adresse deiner Torwache.</p>
  {:else if load.data.domains.length <= 1}
    <p class="mb-3 text-sm">Adresse für das Formular <code class="break-all">{code.address}</code></p>
  {/if}
  <p class="mb-3 border-l-2 border-warning pl-3 text-sm">
    <strong>Bestehenden Einbau ersetzen?</strong>
    Der neue Code verwendet <code>data-action="default"</code> statt <code>data-action="contact"</code>.
    Übernimm die Aktion, die dein Formularserver erwartet. Sonst kann er gültige Einsendungen abweisen.
  </p>
  <Copy multiline label="Ins Formular einbauen" value={code.html} />
  <p class="mb-3 text-sm text-muted-foreground">
    Der Server des Formulars prüft jede Einsendung bei <code class="[overflow-wrap:anywhere]">{code.verify_url}</code> mit dem geheimen Schlüssel.
  </p>
{/if}
<p class="mb-3 text-sm text-muted-foreground">
  Mehrere Formulare? Mit <code class="whitespace-nowrap">data-form="kontakt"</code> neben <code class="whitespace-nowrap">data-action</code> erscheint jedes unter „Woher die Abweisungen kommen“ mit seinem Namen.
</p>
