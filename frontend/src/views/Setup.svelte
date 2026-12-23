<script lang="ts">
  import { api, ApiError } from '$lib/api';
  import { createPasskey } from '$lib/webauthn';
  import { go, route } from '$lib/router.svelte';
  import { Button } from '$lib/components/ui/button';
  import { Input } from '$lib/components/ui/input';
  import { Label } from '$lib/components/ui/label';
  import Seal from '$lib/components/Seal.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';

  let { done }: { done: () => void } = $props();
  const code = new URLSearchParams(route.query).get('code') ?? '';
  let step = $state<{ options: any; kind: 'first' | 'recovery' | 'invite' | 'passkey'; name: string | null } | null>(null);
  let error = $state('');
  let busy = $state(false);
  let label = $state('');

  const start = () => api('POST', '/admin/v1/auth/register/options', { code }).then(
    (answer) => (step = answer),
    (e) => (error = e.message),
  );
  start();

  async function setUp(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = '';
    try {
      const credential = await createPasskey(step!.options);
      await api('POST', '/admin/v1/auth/register', { code, label: label.trim(), credential });
      go('/', true);
      done();
    } catch (failed) {
      error = failed instanceof ApiError ? failed.message : 'Der Passkey wurde nicht angelegt. Du kannst es noch einmal versuchen.';
      // the challenge is used up; a new one for the next try
      await start();
      busy = false;
    }
  }
</script>

<div class="band"></div>
<main class="mx-auto grid min-h-[calc(100dvh-34px)] max-w-md content-center p-4 sm:p-6">
<div class="frame grid gap-5 p-6 sm:p-8">
  <!-- empty rings: nothing is set up or checked yet -->
  <div class="flex justify-center"><Seal name="Torwache" state="off" size="size-24" /></div>
  <h1 class="text-center">
    {step?.kind === 'passkey' ? 'Weiteren Passkey anlegen' : step?.kind === 'recovery' ? 'Neuen Passkey einrichten' : 'Zugang einrichten'}
  </h1>
  {#if step}
    <p class="text-muted-foreground">
      {#if step.kind === 'first'}Du richtest den ersten Zugang zu Torwache ein.
      {:else if step.kind === 'recovery'}Mit deinem bisherigen Namen kommt der neue Passkey zu deinem Zugang; den verlorenen entfernst du danach unter „Zugänge“. Ein anderer Name legt einen zweiten Zugang an.
      {:else if step.kind === 'invite'}Du bist als <strong>{step.name}</strong> eingeladen.
      {:else}Ein weiterer Passkey für <strong>{step.name}</strong>.{/if}
      Ein Passkey meldet dich mit Fingerabdruck, Gesicht oder Geräte-Code an, ganz ohne Passwort.
    </p>
    <form class="grid gap-3" onsubmit={setUp}>
      {#if step.kind === 'first' || step.kind === 'recovery'}
        <div class="grid gap-2"><Label for="label">{step.kind === 'recovery' ? 'Dein bisheriger Name' : 'Dein Name'}</Label><Input id="label" autocomplete="name" required maxlength={60} bind:value={label} /></div>
      {:else if step.kind === 'passkey'}
        <div class="grid gap-2"><Label for="label">Name für diesen Passkey</Label><Input id="label" required maxlength={60} placeholder="z. B. Handy" bind:value={label} /></div>
      {/if}
      <Button type="submit" size="lg" disabled={busy}>Passkey anlegen</Button>
    </form>
  {:else if !error}
    <Skeleton rows={2} height="h-12" />
  {/if}
  {#if error}
    <p role="alert" class="text-destructive">{error}</p>
    {#if !step}<a href="/" class="lk text-link">Zur Anmeldung</a>{/if}
  {/if}
</div>
</main>
