import { api } from './api';
import { checks, listNames, merge } from './settings';
import { number } from './format';
import { Work } from './work.svelte';
import { calm } from './motion';

// signed out is told by the sign-in page; the draft stays and is saved after it
const said = (e: unknown) => ((e as { status?: number }).status === 401 ? '' : (e as Error).message);

/** Unsaved changes of one section: kept here, checked and resolved by a dry run of the server. */
export class Draft {
  patch = $state<any>({});
  /** What the server would answer if the patch were saved. */
  preview = $state<any>(null);
  error = $state('');
  busy = $state(false);
  checking = $state(false);
  /** Saving failed, not the input: the same changes can be sent again. */
  retry = $state(false);
  /** The check before saving got no answer about the input, so it can simply be asked again. */
  unchecked = $state(false);
  work = new Work();
  #path: () => string;
  #latest = 0;

  constructor(path: () => string) {
    this.#path = path;
  }

  get dirty() {
    return Object.keys(this.patch).length > 0;
  }

  get previewFailed() {
    return !this.retry && (this.unchecked || !!this.error);
  }

  async edit(part: any) {
    this.patch = merge($state.snapshot(this.patch), part);
    this.work.reset();
    this.retry = false;
    this.checking = true;
    const mine = ++this.#latest;
    try {
      const preview = await api('PATCH', `${this.#path()}?dry_run=true`, this.patch);
      if (mine !== this.#latest) return;
      this.preview = preview;
      this.error = '';
      this.unchecked = false;
    } catch (e) {
      if (mine !== this.#latest) return;
      this.error = said(e);
      const status = (e as { status?: number }).status ?? 0;
      // after a new sign-in (401) the check has to be asked again as well
      this.unchecked = status < 400 || status === 401 || status >= 500;
    } finally {
      if (mine === this.#latest) this.checking = false;
    }
  }

  discard() {
    this.#latest++;
    this.patch = {};
    this.preview = null;
    this.error = '';
    this.retry = false;
    this.unchecked = false;
    this.checking = false;
  }

  async save(after: () => Promise<unknown>) {
    this.busy = true;
    this.retry = false;
    this.error = '';
    const sent = this.#latest;
    try {
      await this.work.run(() => api('PATCH', this.#path(), this.patch));
      // the tick is written before the bar rolls in
      if (!calm()) await new Promise((done) => setTimeout(done, 400));
      await after();
      // what was changed meanwhile stays unsaved
      if (sent === this.#latest) this.discard();
      else await this.edit({});
    } catch (e) {
      this.error = said(e);
      this.retry = true;
    }
    this.busy = false;
  }
}

/** What the change would have meant for the visitors of the last seven days. */
export function effect(before: any, after: any, totals: Record<string, number> | null): string {
  if (!totals) return '';
  const hits: [string, any, any][] = [['automation', before.automation, after.automation]];
  for (const key of Object.keys(listNames)) hits.push([key, before.ip_lists[key], after.ip_lists[key]]);
  const harder = hits
    .filter(([, was, is]) => was.mode.value !== 'raise' && is.mode.value === 'raise')
    .reduce((sum, [key]) => sum + (totals[`${key}_hit`] ?? 0), 0);
  const stricter = hits.some(([, was, is]) => was.mode.value !== 'raise' && is.mode.value === 'raise');
  return stricter ? `In den letzten 7 Tagen wären hier ${number(harder)} Aufgaben etwas schwerer gewesen. ` : '';
}

/** "Tor-Netz von „Zählen“ auf „Erschweren“" */
export function differences(before: any, after: any): string[] {
  const out: string[] = [];
  const said = (values: any, check: (typeof checks)[number]) =>
    check.options(values).find((o) => o.id === check.current(values))?.label;
  for (const check of checks) {
    const [was, is] = [said(before, check), said(after, check)];
    if (was !== is) out.push(`${check.label} von „${was}“ auf „${is}“`);
    else {
      const rank = (values: any) => Math.max(...check.settled(values).map((s) => ['built_in', 'defaults', 'integration'].indexOf(s.from)));
      if (rank(before) !== rank(after)) out.push(`${check.label}: ${rank(after) < rank(before) ? `wieder ${rank(before) === 1 ? 'Voreinstellung' : 'Standardwert'}` : 'eigener Wert'}, unverändert „${is}“`);
    }
  }
  const list = (v: any) => v.join(', ') || 'keine';
  if (list(before.exempt_ips.value) !== list(after.exempt_ips.value)) out.push(`Ausnahmen: ${list(after.exempt_ips.value)}`);
  if (list(before.hosts.value) !== list(after.hosts.value)) out.push(`Websites: ${list(after.hosts.value)}`);
  if (before.active.value !== after.active.value) out.push(after.active.value === 'on' ? 'Schutz einschalten' : 'Schutz ausschalten');
  return out;
}
