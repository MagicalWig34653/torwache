<script lang="ts">
  import { api } from '$lib/api';
  import { ago, when } from '$lib/format';
  import { Load } from '$lib/load.svelte';
  import { holdPage } from '$lib/router.svelte';
  import { session } from '$lib/session.svelte';
  import { Button } from '$lib/components/ui/button';
  import { Input } from '$lib/components/ui/input';
  import { Label } from '$lib/components/ui/label';
  import Card from '$lib/components/Card.svelte';
  import Changes from '$lib/components/Changes.svelte';
  import Confirm from '$lib/components/Confirm.svelte';
  import Copy from '$lib/components/Copy.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import LoadError from '$lib/components/LoadError.svelte';
  import Skeleton from '$lib/components/Skeleton.svelte';
  import { close, drawIn, tear, move } from '$lib/motion';
  import { Work } from '$lib/work.svelte';
  import { flip } from 'svelte/animate';
  import Switch from '$lib/components/Switch.svelte';

  const load = new Load(async () => {
    const [people, keys, history] = await Promise.all([
      api('GET', '/admin/v1/people'),
      api('GET', '/admin/v1/agent-keys'),
      api('GET', '/admin/v1/access/changes'),
    ]);
    return { ...people, keys: keys.keys as any[], history: history.changes as any[] };
  });
  load.reload();

  type Open =
    | { kind: 'invite' | 'connect' | 'password' }
    | { kind: 'link'; url: string; name: string | null; expires: number }
    | { kind: 'key'; name: string; key: string }
    | { kind: 'confirm'; title: string; text: string; action: string; run: () => Promise<unknown> };
  let dialog = $state<Open | null>(null);
  let name = $state('');
  let write = $state(false);
  let password = $state('');
  let failed = $state('');
  let done = $state('');
  let busy = $state(false);
  const work = new Work();

  function open(kind: 'invite' | 'connect' | 'password') {
    name = password = failed = done = '';
    work.reset();
    write = false;
    dialog = { kind };
  }

  async function act(run: () => Promise<void>) {
    busy = true;
    failed = '';
    try {
      await work.run(run);
    } catch (e) {
      failed = (e as Error).message;
      tear(document.querySelector('dialog[open]'));
    }
    busy = false;
  }

  const link = (body: { name?: string }) =>
    act(async () => {
      const made = await api('POST', '/admin/v1/setup-links', body);
      dialog = { kind: 'link', url: made.url, expires: made.expires, name: body.name ?? null };
      await load.reload();
    });

  const invite = (e: SubmitEvent) => (e.preventDefault(), link({ name: name.trim() }));

  const connect = (e: SubmitEvent) => {
    e.preventDefault();
    act(async () => {
      const made = await api('POST', '/admin/v1/agent-keys', { name: name.trim(), write });
      dialog = { kind: 'key', name: made.name, key: made.key };
      await load.reload();
    });
  };

  const setPassword = (e: SubmitEvent) => {
    e.preventDefault();
    act(async () => {
      await api('PUT', '/admin/v1/password', { password });
      dialog = null;
      done = 'Das Passwort ist gespeichert.';
      await load.reload();
    });
  };

  const switchPassword = (on: boolean) =>
    act(async () => {
      await api('PUT', '/admin/v1/settings/password-login', { on });
      await load.reload();
    });

  const signOut = () =>
    act(async () => {
      await api('POST', '/admin/v1/auth/logout');
      session.me = null;
    });

  const confirm = (title: string, text: string, action: string, path: string) =>
    (dialog = { kind: 'confirm', title, text, action, run: async () => (await api('DELETE', path), await load.reload()) });

  const lastUsed = (person: any) => Math.max(0, ...person.passkeys.map((k: any) => k.last_used ?? k.created));

  function sentence(c: any): string {
    const gone = c.action === 'remove';
    switch (c.what) {
      case 'setup_link':
        return c.label ? `Einladung für ${c.label} erstellt` : 'Einrichtungs-Link erstellt';
      case 'person':
        return gone ? `${c.label} entfernt` : `${c.label} hat den Zugang eingerichtet`;
      case 'passkey':
        return gone ? `Passkey „${c.label}“ entfernt` : `Passkey „${c.label}“ hinzugefügt`;
      case 'password_login':
        return gone ? 'Anmeldung mit Passwort ausgeschaltet' : 'Anmeldung mit Passwort eingeschaltet';
      case 'password':
        return 'Passwort festgelegt';
      case 'assistant':
        return gone ? `„${c.label}“ widerrufen` : `„${c.label}“ verbunden`;
      default:
        return 'Zugang geändert';
    }
  }
  const history = $derived((load.data?.history ?? []).map((c: any) => ({ ...c, text: sentence(c) })));
  const mcp = `${location.origin}/mcp`;

  // the key is shown only once
  $effect(() => (dialog?.kind === 'key' ? holdPage() : undefined));
</script>

{#snippet plus()}<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>{/snippet}

<h1>Zugänge</h1>
<p class="mb-5 text-muted-foreground">Wer die Verwaltung öffnen darf: Personen und KI-Assistenten.</p>

{#if done}<p role="status" class="stamped mb-3 border-[1.5px] border-success px-4 py-3 text-success">{done}</p>{/if}
{#if failed && !dialog}<p role="alert" class="mb-3 text-destructive">{failed}</p>{/if}

{#if load.error}
  <LoadError message={load.error} retry={() => load.reload()} />
{:else if !load.data}
  <Skeleton />
{:else}
  <div class="grid gap-4">
    <Card title="Personen">
      {#snippet actions()}<Button onclick={() => open('invite')}>{@render plus()}Person einladen</Button>{/snippet}
      <ul>
        {#each load.data.people as person (person.id)}
          <li animate:flip={move} in:drawIn out:close class="border-b-[1.5px] border-hairline py-3">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="min-w-0">
                <p class="title break-words">{person.name}{#if person.me}<span class="ml-1 font-normal text-muted-foreground">(du)</span>{/if}</p>
                <p class="text-sm text-muted-foreground">
                  {person.passkeys.length === 1 ? '1 Passkey' : `${person.passkeys.length} Passkeys`}{person.has_password ? ' und Passwort' : ''} · {lastUsed(person) ? `zuletzt ${ago(lastUsed(person))}` : 'noch nie angemeldet'}
                </p>
              </div>
              <div class="flex flex-wrap gap-2">
                {#if person.me}
                  <Button variant="outline" disabled={busy} onclick={() => link({})}>Passkey hinzufügen</Button>
                  {#if load.data.password_login}<Button variant="outline" onclick={() => open('password')}>Passwort festlegen</Button>{/if}
                  <Button variant="outline" disabled={busy} onclick={signOut}>Abmelden</Button>
                {:else}
                  <Button variant="destructive" onclick={() => confirm(`${person.name} entfernen?`, `${person.name} wird sofort abgemeldet und kann die Verwaltung nicht mehr öffnen.`, 'Person entfernen', `/admin/v1/people/${person.id}`)}>Entfernen</Button>
                {/if}
              </div>
            </div>
            {#if person.me && person.passkeys.length > 1}
              <ul class="mt-2 border-l-[1.5px] border-hairline pl-3">
                {#each person.passkeys as key (key.id)}
                  <li class="flex flex-wrap items-center justify-between gap-2 py-1">
                    <span class="break-words">{key.label} <span class="text-sm text-muted-foreground">· zuletzt {ago(key.last_used ?? key.created)}</span></span>
                    <button type="button" class="lk min-h-11 text-destructive" aria-label="Passkey {key.label} entfernen" onclick={() => confirm(`Passkey „${key.label}“ entfernen?`, 'Mit diesem Gerät kannst du dich danach nicht mehr anmelden.', 'Passkey entfernen', `/admin/v1/passkeys/${key.id}`)}>Entfernen</button>
                  </li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
    </Card>

    <Card title="KI-Assistenten">
      {#snippet actions()}<Button onclick={() => open('connect')}>{@render plus()}Assistent verbinden</Button>{/snippet}
      {#if load.data.keys.length}
        <ul>
          {#each load.data.keys as key (key.id)}
            <li animate:flip={move} in:drawIn out:close class="flex flex-wrap items-center justify-between gap-2 border-b-[1.5px] border-hairline py-3">
              <div class="min-w-0">
                <p class="title break-words">{key.name}</p>
                <p class="text-sm text-muted-foreground">{key.write ? 'Lesen und ändern' : 'Nur lesen'} · {key.last_used ? `zuletzt ${ago(key.last_used)}` : 'noch nie benutzt'}</p>
              </div>
              <Button variant="destructive" onclick={() => confirm(`„${key.name}“ widerrufen?`, 'Der Assistent verliert sofort den Zugriff. Für einen neuen Zugriff verbindest du ihn neu.', 'Zugriff widerrufen', `/admin/v1/agent-keys/${key.id}`)}>Widerrufen</Button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="text-muted-foreground">Kein Assistent verbunden. Verbinde einen, wenn eine KI die Statistik lesen oder Einstellungen ändern soll.</p>
      {/if}
      <p class="mt-3 text-sm text-muted-foreground">Assistenten sehen dieselben Funktionen wie hier, nicht mehr. Zugänge selbst kann nur eine Person vergeben.</p>
    </Card>

    <Card>
      <div class="flex items-center justify-between gap-4">
        <div>
          <h2 class="title">Anmeldung mit Benutzername und Passwort</h2>
          <p class="text-sm text-muted-foreground">Zusätzlich zu Passkeys, z. B. für ein Gerät ohne Passkey. Standard: aus.</p>
        </div>
        <Switch label="Anmeldung mit Benutzername und Passwort" checked={load.data.password_login} disabled={busy} change={switchPassword} />
      </div>
    </Card>

    <Card title="Änderungen"><Changes changes={history} empty="Noch keine Änderungen an Zugängen." /></Card>
  </div>
{/if}

{#if dialog?.kind === 'invite'}
  <Dialog title="Person einladen" close={() => (dialog = null)}>
    <form class="grid gap-3" onsubmit={invite}>
      <div class="grid gap-2"><Label for="person">Name der Person</Label><Input id="person" aria-invalid={/Name/.test(failed) || undefined} aria-describedby={/Name/.test(failed) ? 'person-error' : undefined} required maxlength={60} bind:value={name} /></div>
      <p class="text-sm text-muted-foreground">Du bekommst einen Link, den du der Person selbst schickst. Er gilt 15 Minuten und nur einmal. Alle Personen dürfen dasselbe.</p>
      {#if failed}<p id="person-error" role="alert" class="text-destructive">{failed}</p>{/if}
      <div class="flex justify-end gap-2">
        <Button variant="outline" onclick={() => (dialog = null)}>Abbrechen</Button>
        <Button type="submit" work={work.state} disabled={busy}>Link erstellen</Button>
      </div>
    </form>
  </Dialog>
{:else if dialog?.kind === 'link'}
  <Dialog title={dialog.name ? `Einladung für ${dialog.name}` : 'Passkey auf einem weiteren Gerät'} close={() => (dialog = null)}>
    <Copy label={dialog.name ? 'Diesen Link an die Person schicken' : 'Diesen Link auf dem anderen Gerät öffnen'} value={dialog.url} />
    <p class="mb-3 text-sm text-muted-foreground">Gilt bis {when(dialog.expires)} und nur einmal.</p>
    <div class="flex flex-wrap justify-end gap-2">
      {#if !dialog.name}<Button variant="outline" href={dialog.url}>Auf diesem Gerät anlegen</Button>{/if}
      <Button onclick={() => (dialog = null)}>Fertig</Button>
    </div>
  </Dialog>
{:else if dialog?.kind === 'connect'}
  <Dialog title="Assistent verbinden" close={() => (dialog = null)}>
    <form class="grid gap-3" onsubmit={connect}>
      <div class="grid gap-2"><Label for="assistant">Name</Label><Input id="assistant" aria-invalid={/Name/.test(failed) || undefined} aria-describedby={/Name/.test(failed) ? 'assistant-error' : undefined} required maxlength={60} placeholder="z. B. Claude" bind:value={name} /></div>
      <fieldset class="grid gap-2">
        <legend class="mb-1 text-sm font-medium">Darf</legend>
        <label class="flex min-h-11 items-center gap-2"><input type="radio" name="may" checked={!write} onchange={() => (write = false)} />Nur lesen</label>
        <label class="flex min-h-11 items-center gap-2"><input type="radio" name="may" checked={write} onchange={() => (write = true)} />Lesen und ändern</label>
      </fieldset>
      {#if failed}<p id="assistant-error" role="alert" class="text-destructive">{failed}</p>{/if}
      <div class="flex justify-end gap-2">
        <Button variant="outline" onclick={() => (dialog = null)}>Abbrechen</Button>
        <Button type="submit" work={work.state} disabled={busy}>Verbinden</Button>
      </div>
    </form>
  </Dialog>
{:else if dialog?.kind === 'key'}
  <Dialog title="„{dialog.name}“ verbinden" close={() => {}}>
    <p class="mb-4 border-[1.5px] border-warning px-4 py-3 text-warning">Den Zugangsschlüssel siehst du nur jetzt. Trage beides im Assistenten ein.</p>
    <Copy label="Adresse (MCP)" value={mcp} />
    <Copy label="Zugangsschlüssel" value={dialog.key} />
    <div class="flex justify-end"><Button onclick={() => (dialog = null)}>Ich habe den Schlüssel gespeichert</Button></div>
  </Dialog>
{:else if dialog?.kind === 'password'}
  <Dialog title="Passwort festlegen" close={() => (dialog = null)}>
    <form class="grid gap-3" onsubmit={setPassword}>
      <p class="text-muted-foreground">Dein Benutzername ist <strong>{session.me?.actor}</strong>.</p>
      <div class="grid gap-2"><Label for="new-password">Neues Passwort (mindestens 12 Zeichen)</Label><Input id="new-password" type="password" autocomplete="new-password" required minlength={12} bind:value={password} /></div>
      {#if failed}<p role="alert" class="text-destructive">{failed}</p>{/if}
      <div class="flex justify-end gap-2">
        <Button variant="outline" onclick={() => (dialog = null)}>Abbrechen</Button>
        <Button type="submit" work={work.state} disabled={busy}>Speichern</Button>
      </div>
    </form>
  </Dialog>
{:else if dialog?.kind === 'confirm'}
  <Confirm title={dialog.title} text={dialog.text} action={dialog.action} run={dialog.run} close={() => (dialog = null)} />
{/if}
