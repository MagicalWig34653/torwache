<script lang="ts">
  import { api, ApiError } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { usePasskey } from '$lib/webauthn';
  import { Button } from '$lib/components/ui/button';
  import { Input } from '$lib/components/ui/input';
  import { Label } from '$lib/components/ui/label';
  import Seal from '$lib/components/Seal.svelte';

  let { done }: { done: () => void } = $props();
  let busy = $state(false);
  let error = $state('');
  let passwordOn = $state(false);
  let off = $state(false);
  let name = $state('');
  let password = $state('');

  api('GET', '/admin/v1/auth/info').then(
    (info) => (passwordOn = info.password_login),
    (e: ApiError) => {
      // without TORWACHE_ADMIN_ORIGIN nobody can sign in
      if (e.status === 404) off = true;
      else error = e.message;
    },
  );

  async function signIn(run: () => Promise<unknown>) {
    busy = true;
    error = '';
    try {
      await run();
      session.ended = false;
      done();
    } catch (e) {
      error = e instanceof ApiError ? e.message : 'Die Anmeldung mit dem Passkey wurde abgebrochen.';
    }
    busy = false;
  }

  const passkey = () =>
    signIn(async () => {
      const { login_id, options } = await api('POST', '/admin/v1/auth/login/options', {});
      await api('POST', '/admin/v1/auth/login', { login_id, credential: await usePasskey(options) });
    });

  function withPassword(e: SubmitEvent) {
    e.preventDefault();
    signIn(() => api('POST', '/admin/v1/auth/password-login', { name, password }));
  }
</script>

<div class="band"></div>
<main class="mx-auto grid min-h-[calc(100dvh-34px)] max-w-md content-center p-4 sm:p-6">
<div class="frame grid gap-5 p-6 sm:p-8">
  <div class="text-center">
    <div class="mb-3 flex justify-center"><Seal name="Torwache" size="size-24" state="off" /></div>
    <h1>Torwache</h1>
    <p class="text-muted-foreground">Verwaltung des Formularschutzes</p>
  </div>
  {#if off}
    <p class="border-[1.5px] border-warning px-4 py-3 text-warning">Die Anmeldung ist auf diesem Server noch nicht eingerichtet. Wer Torwache betreibt, muss die Adresse dieser Seite hinterlegen.</p>
  {:else}
    {#if session.ended}<p role="status" class="border-[1.5px] border-warning px-4 py-3 text-warning">Du wurdest abgemeldet. Bitte melde dich noch einmal an.{session.me ? ' Deine Änderungen sind noch da.' : ''}</p>{/if}
    <Button size="lg" disabled={busy} onclick={passkey}>Mit Passkey anmelden</Button>
    {#if passwordOn}
      <form class="grid gap-3 border-t-[1.5px] border-hairline pt-4" onsubmit={withPassword}>
        <div class="grid gap-2"><Label for="name">Benutzername</Label><Input id="name" autocomplete="username" required bind:value={name} /></div>
        <div class="grid gap-2"><Label for="password">Passwort</Label><Input id="password" type="password" autocomplete="current-password" required bind:value={password} /></div>
        <Button variant="outline" type="submit" disabled={busy}>Mit Passwort anmelden</Button>
      </form>
    {/if}
    {#if error}<p role="alert" class="text-destructive">{error}</p>{/if}
    <p class="text-sm text-muted-foreground">Noch kein Zugang? Jemand mit Zugang lädt dich unter „Zugänge“ ein. Beim ersten Start steht der Einrichtungs-Link im Protokoll des Servers.</p>
  {/if}
</div>
</main>
