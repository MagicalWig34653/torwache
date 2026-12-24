/** The checks of a way in, in the words of the page. */

export type Settled = { value: any; from: 'built_in' | 'defaults' | 'integration' };

export type Option = { id: string; label: string; patch: any };

export type Check = {
  key: string;
  label: string;
  help: (values: any) => string;
  /** The parts of the settings this check writes; `null` there means "take the inherited value". */
  reset: any;
  /** Where the values of this check come from. */
  settled: (values: any) => Settled[];
  /** The id of what applies now. */
  current: (values: any) => string;
  options: (values: any) => Option[];
};

const seconds = (s: number) => `${s.toLocaleString('de-DE')} ${s === 1 ? 'Sekunde' : 'Sekunden'}`;
const effort: Record<number, string> = {
  14: 'Sehr leicht (kaum messbar)',
  16: 'Leicht (unter 1 s)',
  18: 'Normal (etwa 1 s)',
  20: 'Hoch (einige Sekunden)',
  22: 'Sehr hoch (deutlich spürbar)',
};
const rates: [string, string, number, number][] = [
  ['strict', 'Streng', 20, 64],
  ['normal', 'Normal', 40, 128],
  ['lenient', 'Locker', 120, 400],
];

function signal(key: string, label: string, path: (v: any) => any, wrap: (p: any) => any, help = ''): Check {
  return {
    key,
    label,
    help: (v) => (path(v).loaded === false ? 'Diese Liste ist auf dem Server nicht eingerichtet.' : help),
    reset: wrap({ mode: null }),
    settled: (v) => [path(v).mode],
    current: (v) => path(v).mode.value,
    options: (v) =>
      (path(v).loaded === false ? ['off'] : ['off', 'count', 'raise']).map((id) => ({
        id,
        label: { off: 'Aus', count: 'Zählen', raise: 'Erschweren' }[id]!,
        patch: wrap({ mode: id }),
      })),
  };
}

export const checks: Check[] = [
  {
    key: 'min_age',
    label: 'Mindestzeit bis zum Abschicken',
    help: () => 'Wer schneller abschickt, wird abgewiesen.',
    reset: { min_age: { mode: null, seconds: null } },
    settled: (v) => [v.min_age.mode, v.min_age.seconds],
    current: (v) => (v.min_age.mode.value === 'off' ? 'off' : String(v.min_age.seconds.value)),
    options: (v) => [
      { id: 'off', label: 'Aus', patch: { min_age: { mode: 'off' } } },
      ...[...new Set([0.5, 1, 1.5, 2, 3, 5, v.min_age.seconds.value as number])]
        .sort((a, b) => a - b)
        .map((s) => ({ id: String(s), label: seconds(s), patch: { min_age: { mode: 'on', seconds: s } } })),
    ],
  },
  {
    key: 'pow',
    label: 'Rechenaufwand',
    help: () => 'Wie lange das Gerät des Besuchers unbemerkt rechnet.',
    reset: { pow: { bits: null } },
    settled: (v) => [v.pow.bits],
    current: (v) => String(v.pow.bits.value),
    options: (v) =>
      [...new Set([14, 16, 18, 20, 22, v.pow.bits.value as number])]
        .sort((a, b) => a - b)
        .map((b) => ({ id: String(b), label: effort[b] ?? `Eigene Stufe ${b}`, patch: { pow: { bits: b } } })),
  },
  {
    key: 'rate',
    label: 'Versuche je Adresse',
    help: (v) =>
      v.rate.mode.value === 'off'
        ? 'Beliebig viele Versuche sind erlaubt.'
        : `Ab ${v.rate.raise_at.value} Versuchen in ${v.rate.window_s.value / 60} Minuten schwerer, ab ${v.rate.slow_at.value} deutlich schwerer.`,
    reset: { rate: { mode: null, raise_at: null, slow_at: null } },
    settled: (v) => [v.rate.mode, v.rate.raise_at, v.rate.slow_at],
    current: (v) => {
      if (v.rate.mode.value === 'off') return 'off';
      const found = rates.find(([, , a, b]) => a === v.rate.raise_at.value && b === v.rate.slow_at.value);
      return found?.[0] ?? 'own';
    },
    options: (v) => [
      { id: 'off', label: 'Aus', patch: { rate: { mode: 'off' } } },
      ...rates.map(([id, label, raise_at, slow_at]) => ({ id, label, patch: { rate: { mode: 'on', raise_at, slow_at } } })),
      ...(rates.some(([, , a, b]) => a === v.rate.raise_at.value && b === v.rate.slow_at.value)
        ? []
        : [{ id: 'own', label: 'Eigene Grenzen', patch: { rate: { mode: 'on' } } }]),
    ],
  },
  signal('automation', 'Automatisierter Browser', (v) => v.automation, (p) => ({ automation: p }), 'Browser, die von einem Programm gesteuert werden.'),
  signal('tor', 'Tor-Netz', (v) => v.ip_lists.tor, (p) => ({ ip_lists: { tor: p } })),
  signal('spamhaus_drop', 'Spamhaus-Sperrliste', (v) => v.ip_lists.spamhaus_drop, (p) => ({ ip_lists: { spamhaus_drop: p } })),
  signal('datacenter', 'Rechenzentren', (v) => v.ip_lists.datacenter, (p) => ({ ip_lists: { datacenter: p } })),
  {
    key: 'done_message',
    label: 'Hinweis nach der Prüfung',
    help: () => '„Sicherheitsprüfung abgeschlossen“ im Formular; bei „Aus“ nicht mehr sichtbar.',
    reset: { done_message: null },
    settled: (v) => [v.done_message],
    current: (v) => v.done_message.value,
    options: () => ['on', 'off'].map((id) => ({ id, label: words[id], patch: { done_message: id } })),
  },
];

export const listNames: Record<string, string> = {
  tor: 'Tor-Netz',
  spamhaus_drop: 'Spamhaus-Sperrliste',
  datacenter: 'Rechenzentren',
};

export const listHints: Record<string, string> = {
  tor: 'Anonymisierungsnetz',
  spamhaus_drop: 'Netze, die für Missbrauch bekannt sind',
  datacenter: 'Server statt Haushalte',
};

export const stateNames: Record<string, [string, string]> = {
  ok: ['Geschützt', 'good'],
  weakened: ['Schutz abgeschwächt', 'warn'],
  off: ['Ausgeschaltet', 'quiet'],
  secret_missing: ['Geheimer Schlüssel fehlt', 'bad'],
  restricted: ['Eingeschränkt', 'warn'],
  removed: ['Gelöscht', 'quiet'],
  unreachable: ['Nicht erreichbar', 'bad'], // domains are entered and none is active
};

/** The seal that goes with a state. */
export const sealOf = (state: string): 'ok' | 'weak' | 'bad' | 'off' =>
  ({ good: 'ok', warn: 'weak', bad: 'bad', quiet: 'off' } as const)[stateNames[state]?.[1] as 'good'] ?? 'off';

/** The same merge as the server: nested objects, `null` stays to remove a value. */
export function merge(into: any, patch: any): any {
  if (typeof patch !== 'object' || patch === null || Array.isArray(patch)) return patch;
  const out = typeof into === 'object' && into !== null && !Array.isArray(into) ? { ...into } : {};
  for (const [k, v] of Object.entries(patch)) out[k] = merge(out[k], v);
  return out;
}

const fieldNames: Record<string, string> = {
  title: 'Name',
  hosts: 'Websites',
  active: 'Schutz',
  'min_age.mode': 'Mindestzeit',
  'min_age.seconds': 'Mindestzeit (Sekunden)',
  'pow.bits': 'Rechenaufwand',
  'rate.mode': 'Versuche je Adresse',
  'rate.raise_at': 'Versuche bis schwerer',
  'rate.slow_at': 'Versuche bis deutlich schwerer',
  'rate.reject_at': 'Versuche bis abgewiesen', // history written before the rate stopped refusing
  'rate.window_s': 'Zeitraum der Versuche (Sekunden)',
  'automation.mode': 'Automatisierter Browser',
  done_message: 'Hinweis nach der Prüfung',
  'ip_lists.tor.mode': 'Tor-Netz',
  'ip_lists.spamhaus_drop.mode': 'Spamhaus-Sperrliste',
  'ip_lists.datacenter.mode': 'Rechenzentren',
  exempt_ips: 'Ausnahmen',
};
const words: Record<string, string> = { on: 'Ein', off: 'Aus', count: 'Zählen', raise: 'Erschweren' };

function said(value: unknown, path: string, unset: string): string {
  if (path === 'pow.bits' && typeof value === 'number') return effort[value]?.split(' (')[0] ?? `Stufe ${value}`;
  if (value === undefined || value === null) return unset;
  if (Array.isArray(value)) return value.length ? value.join(', ') : 'keine';
  if (typeof value === 'number') return value.toLocaleString('de-DE');
  return words[String(value)] ?? String(value);
}

/** A choice of "attempts per address" is stored as mode and two limits: told as the one choice. */
function named(fields: any[], unset: string): any[] {
  const find = (path: string) => fields.find((f) => f.path === path);
  const [mode, raise, slow] = ['rate.mode', 'rate.raise_at', 'rate.slow_at'].map(find);
  if (!raise || !slow) return fields;
  const preset = (side: 'from' | 'to') => {
    if (mode?.[side] === 'off') return 'Aus';
    if (raise[side] === undefined || raise[side] === null) return unset;
    return rates.find(([, , a, b]) => a === raise[side] && b === slow[side])?.[1] ?? 'Eigene Grenzen';
  };
  const one = { path: 'rate.mode', from: preset('from'), to: preset('to') };
  return [one, ...fields.filter((f) => ![mode, raise, slow].includes(f))];
}

/** One line of the history of the settings. */
export function sentence(change: any): string {
  if (change.action === 'create' && change.integration) return 'Angelegt';
  if (change.action === 'remove') return 'Gelöscht';
  // on the shared defaults an unset value is the built-in one
  const unset = change.integration ? 'Standardwert' : 'Voreinstellung';
  const parts = named(change.fields, unset)
    .filter((f: any) => fieldNames[f.path])
    .map((f: any) => `${fieldNames[f.path]} von „${said(f.from, f.path, unset)}“ auf „${said(f.to, f.path, unset)}“`);
  if (parts.length) return parts.join(', ');
  if (change.action === 'create') return 'Standardwerte angelegt';
  return 'Geheimer Schlüssel erneuert';
}
