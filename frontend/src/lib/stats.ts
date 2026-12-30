export type Range = { id: string; label: string; since: string; resolution: 'hour' | 'day'; slots: number };
export type Period = { range: Range; from: number; to: number };

export const ranges: Range[] = [
  { id: '24h', label: '24 Std.', since: 'letzte 24 Stunden', resolution: 'hour', slots: 24 },
  { id: '7d', label: '7 Tage', since: 'letzte 7 Tage', resolution: 'day', slots: 7 },
  { id: '30d', label: '30 Tage', since: 'letzte 30 Tage', resolution: 'day', slots: 30 },
  { id: '12m', label: '12 Monate', since: 'letzte 12 Monate', resolution: 'day', slots: 12 },
];

const slotWidth = (range: Range) => (range.resolution === 'hour' ? 3_600_000 : 86_400_000);
const monthStart = (date: Date, offset: number) => Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + offset, 1);

/** The current slot and the preceding slots, ending just after the selected instant. */
export function spanOf(range: Range, end = Date.now()): Period {
  const width = slotWidth(range);
  const from = range.id === '12m'
    ? monthStart(new Date(end), 1 - range.slots)
    : end - (end % width) - (range.slots - 1) * width;
  return { range, from, to: end + 1 };
}

export function statsPath({ range, from, to }: Period, integration?: string) {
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

export function bars(period: Period, integrations: any[]) {
  const { range } = period;
  const slots = integrations.flatMap((i) => i.series);
  const first = new Date(period.from);
  const start = (index: number) =>
    range.id === '12m' ? monthStart(first, index) : period.from + index * slotWidth(range);

  return Array.from({ length: range.slots }, (_, index) => {
    const from = start(index);
    const to = Math.min(start(index + 1), period.to);
    const { label, full } = barLabels(range, from);
    const inside = slots.filter((s) => s.time >= from && s.time < to);
    return {
      label,
      full,
      passed: inside.reduce((a, s) => a + s.passed, 0),
      rejected: inside.reduce((a, s) => a + s.rejected, 0),
    };
  });
}

function barLabels(range: Range, from: number) {
  const date = new Date(from);
  const day = (options: Intl.DateTimeFormatOptions) => date.toLocaleDateString('de-DE', { timeZone: 'UTC', ...options });
  if (range.id === '12m') {
    return { label: day({ month: 'narrow' }), full: day({ month: 'long', year: 'numeric' }) };
  }
  if (range.resolution === 'hour') {
    const hour = date.toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
    return { label: hour.slice(0, 2), full: `${hour} Uhr` };
  }
  return {
    label: range.slots === 7 ? day({ weekday: 'short' }) : day({ day: 'numeric' }) + '.',
    full: day({ day: 'numeric', month: 'long' }),
  };
}
