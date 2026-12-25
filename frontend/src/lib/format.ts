export const number = (n: number) => n.toLocaleString('de-DE');

/** "19.12.2026" */
export const date = (ms: number) =>
  new Date(ms).toLocaleDateString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric' });

/** "19.12., 08:30" */
export const when = (ms: number) => {
  const at = new Date(ms);
  // the year only where it is not the current one: changes are kept for 13 months
  const year = at.getFullYear() === new Date().getFullYear() ? undefined : '2-digit';
  return at.toLocaleString('de-DE', { day: '2-digit', month: '2-digit', year, hour: '2-digit', minute: '2-digit' });
};

export function ago(ms: number | null | undefined, now = Date.now()): string {
  if (!ms) return 'noch nie';
  const minutes = Math.floor((now - ms) / 60_000);
  if (minutes < 2) return 'gerade eben';
  if (minutes < 60) return `vor ${minutes} Min.`;
  if (minutes < 24 * 60) return `vor ${Math.floor(minutes / 60)} Std.`;
  const days = Math.floor(minutes / (24 * 60));
  return days === 1 ? 'gestern' : `vor ${days} Tagen`;
}

/** The name in addresses and for assistants, from the name a person types. */
export function slug(title: string, taken: string[]): string {
  const umlauts: Record<string, string> = { ä: 'ae', ö: 'oe', ü: 'ue', ß: 'ss' };
  const base =
    title
      .toLowerCase()
      .replace(/[äöüß]/g, (c) => umlauts[c])
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 50) || 'formular';
  let name = base;
  for (let n = 2; taken.includes(name); n++) name = `${base}-${n}`;
  return name;
}

/** "https://www.example.org/kontakt" is typed, "www.example.org" is meant. */
export const hostOf = (typed: string) =>
  typed.trim().toLowerCase().replace(/^[a-z]+:\/\//, '').replace(/[/?#].*$/, '');
