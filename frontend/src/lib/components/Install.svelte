<script lang="ts">
  import { api } from '$lib/api';
  import Copy from './Copy.svelte';
  let { sitekey, publicUrl }: { sitekey: string; publicUrl: string | null } = $props();
  // an own domain that passed its check comes first: forms are served only there then
  let domain = $state<string | null>(null);
  api('GET', '/admin/v1/domains').then(
    (all) => (domain = all.domains.find((d: any) => d.active)?.name ?? null),
    () => {},
  );
  const known = $derived(domain ? `https://${domain}` : publicUrl);
  const address = $derived(known ?? 'https://ADRESSE-DEINER-TORWACHE');
  // the tag is put together so that the compiler does not take it for one of its own
  const tag = 'script';
  const snippet = $derived(
    [
      `<${tag} src="${address}/turnstile/v0/api.js" async defer></${tag}>`,
      `<div class="cf-turnstile" data-sitekey="${sitekey}"`,
      '     data-action="contact"></div>',
    ].join('\n'),
  );
</script>

<Copy label="Kennung für die Website (öffentlich)" value={sitekey} />
<Copy multiline label="Ins Formular einbauen" value={snippet} />
<p class="mb-3 text-sm text-muted-foreground">
  Der Server des Formulars prüft jede Einsendung bei <code class="[overflow-wrap:anywhere]">{address}/turnstile/v0/siteverify</code> mit dem geheimen Schlüssel.
  {#if !known}Die Adresse deiner Torwache kennt diese Seite nicht; setze sie oben ein.{/if}
</p>
<p class="mb-3 text-sm text-muted-foreground">
  Mehrere Formulare? Mit <code class="whitespace-nowrap">data-form="kontakt"</code> neben <code class="whitespace-nowrap">data-action</code> erscheint jedes unter „Woher die Abweisungen kommen“ mit seinem Namen.
</p>
