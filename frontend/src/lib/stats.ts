export type Range = { id: string; label: string; since: string; ms: number; resolution: 'hour' | 'day'; slots: number };

const DAY = 86_400_000;
export const ranges: Range[] = [
  { id: '24h', label: '24 Std.', since: 'letzte 24 Stunden', ms: DAY, resolution: 'hour', slots: 24 },
  { id: '7d', label: '7 Tage', since: 'letzte 7 Tage', ms: 7 * DAY, resolution: 'day', slots: 7 },
  { id: '30d', label: '30 Tage', since: 'letzte 30 Tage', ms: 30 * DAY, resolution: 'day', slots: 30 },
  { id: '12m', label: '12 Monate', since: 'letzte 12 Monate', ms: 365 * DAY, resolution: 'day', slots: 12 },
];

/** Whole slots: the running one and the ones before it. */
export function spanOf(range: Range, end = Date.now()) {
  const width = range.resolution === 'hour' ? 3_600_000 : DAY;
  return { from: end - (end % width) - (range.ms / width - 1) * width, to: end + 1 };
}

export function statsPath(range: Range, integration?: string, end = Date.now()) {
  const { from, to } = spanOf(range, end);
  const query = new URLSearchParams({ resolution: range.resolution, from: String(from), to: String(to) });
  if (integration) query.set('integration', integration);
  return `/admin/v1/stats?${query}`;
}

/** Sums of the counters over the given integrations. */
export function totals(integrations: any[]) {
  const out: Record<string, number> = {};
  for (const i of integrations) {
    for (const [code, n] of Object.entries<number>(i.totals)) out[code] = (out[code] ?? 0) + n;
    out.passed = (out.passed ?? 0) + i.passed;
    out.rejected = (out.rejected ?? 0) + i.rejected;
  }
  return out;
}

export const raisedOf = (t: Record<string, number>) =>
  Object.entries(t).reduce((sum, [code, n]) => (code.endsWith('_raised') || code === 'rate_slowed' ? sum + n : sum), 0);

export function bars(range: Range, integrations: any[], end = Date.now()) {
  const slots = integrations.flatMap((i) => i.series);
  const starts: { from: number; to: number; label: string; full: string }[] = [];
  const day = (ms: number, o: Intl.DateTimeFormatOptions) => new Date(ms).toLocaleDateString('de-DE', { timeZone: 'UTC', ...o });
  if (range.id === '12m') {
    const now = new Date(end);
    for (let back = 11; back >= 0; back--) {
      const from = Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - back, 1);
      starts.push({
        from,
        to: Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - back + 1, 1),
        label: day(from, { month: 'narrow' }),
        full: day(from, { month: 'long', year: 'numeric' }),
      });
    }
  } else {
    const width = range.resolution === 'hour' ? 3_600_000 : DAY;
    for (let back = range.slots - 1; back >= 0; back--) {
      const from = end - (end % width) - back * width;
      const hour = new Date(from).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
      starts.push({
        from,
        to: from + width,
        label: range.resolution === 'hour' ? hour.slice(0, 2) : range.slots === 7 ? day(from, { weekday: 'short' }) : day(from, { day: 'numeric' }) + '.',
        full: range.resolution === 'hour' ? `${hour} Uhr` : day(from, { day: 'numeric', month: 'long' }),
      });
    }
  }
  return starts.map(({ from, to, label, full }) => {
    const inside = slots.filter((s) => s.time >= from && s.time < to);
    return {
      label,
      full,
      passed: inside.reduce((a, s) => a + s.passed, 0),
      rejected: inside.reduce((a, s) => a + s.rejected, 0),
    };
  });
}
