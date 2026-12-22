<script lang="ts">
  import Copy from './Copy.svelte';
  let { sitekey, publicUrl }: { sitekey: string; publicUrl: string | null } = $props();
  const address = $derived(publicUrl ?? 'https://ADRESSE-DEINER-TORWACHE');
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
  Der Server des Formulars prüft jede Einsendung bei <code class="break-all">{address}/turnstile/v0/siteverify</code> mit dem geheimen Schlüssel.
  {#if !publicUrl}Die Adresse deiner Torwache kennt diese Seite nicht; setze sie oben ein.{/if}
</p>
