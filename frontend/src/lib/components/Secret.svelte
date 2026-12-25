<script lang="ts">
  import { holdPage } from '$lib/router.svelte';
  import { Button } from '$lib/components/ui/button';
  import Copy from './Copy.svelte';
  import Dialog from './Dialog.svelte';
  import Install from './Install.svelte';
  let { title, secret, sitekey, publicUrl, close }: { title: string; secret: string; sitekey: string; publicUrl: string | null; close: () => void } = $props();
  $effect(() => holdPage());
</script>

<Dialog {title} close={() => {}}>
  <p class="mb-4 border-[1.5px] border-warning px-4 py-3 text-warning">
    Den geheimen Schlüssel siehst du nur jetzt. Trage ihn gleich im Formular-System ein. Geht er verloren, erneuerst du ihn.
  </p>
  <Copy label="Geheimer Schlüssel (nur für den Server)" value={secret} />
  <Install {sitekey} {publicUrl} />
  <div class="flex justify-end">
    <Button onclick={close}>Ich habe den Schlüssel gespeichert</Button>
  </div>
</Dialog>
