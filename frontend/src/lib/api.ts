/** The management API. Errors come back as sentences a person understands. */

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
    /** What the server said, for the cases the page has its own words for. */
    public detail: string,
    public data?: Record<string, unknown>,
  ) {
    super(message);
  }
}

let onSignedOut = () => {};
export function whenSignedOut(run: () => void) {
  onSignedOut = run;
}

function words(status: number, detail: string): string {
  if (status === 401) return 'Du bist nicht mehr angemeldet.';
  if (status === 403) return 'Dafür hast du hier keine Berechtigung.';
  if (status === 404) return 'Das gibt es nicht (mehr).';
  if (status === 429) return 'Zu viele Versuche. Bitte warte ein paar Minuten.';
  if (status === 400) return translate(detail);
  return 'Torwache hat gerade ein Problem. Bitte versuche es noch einmal.';
}

function translate(detail: string): string {
  // the domain check writes its messages for people already
  if (/^(Die|Der|Das|Diese|Bitte|Keine) /.test(detail)) return detail;
  const known: [RegExp, string][] = [
    [/link is not valid|code is not valid|not valid \(any more\)/i, 'Dieser Link gilt nicht mehr. Bitte lass dir einen neuen geben.'],
    [/person named/i, 'Eine Person mit diesem Namen gibt es schon.'],
    [/last (person|passkey)/i, 'Die letzte Anmeldemöglichkeit lässt sich nicht entfernen, sonst kommt niemand mehr hinein.'],
    [/at least \d+ characters/i, 'Das Passwort braucht mindestens 12 Zeichen.'],
    [/host|websit/i, 'Die Adresse der Website passt nicht. Schreibe nur den Namen, z. B. www.example.org.'],
    [/exempt|network|address/i, 'Das ist keine gültige Adresse oder kein gültiges Netz, z. B. 198.51.100.0/24.'],
    [/name/i, 'Bitte prüfe den Namen.'],
  ];
  return known.find(([pattern]) => pattern.test(detail))?.[1] ?? 'Diese Eingabe geht so nicht. Bitte prüfe sie.';
}

export async function api<T = any>(method: string, path: string, body?: unknown): Promise<T> {
  let answer: Response;
  try {
    answer = await fetch(path, {
      method,
      headers: body === undefined ? {} : { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(30_000),
    });
  } catch {
    throw new ApiError(0, 'Keine Verbindung zu Torwache. Bitte prüfe das Netz und versuche es noch einmal.', '');
  }
  const data = await answer.json().catch(() => null);
  if (answer.ok) return data as T;
  const detail = String(data?.error ?? '');
  if (answer.status === 401 && !path.startsWith('/admin/v1/auth/')) onSignedOut();
  const message =
    answer.status === 401 && path.startsWith('/admin/v1/auth/')
      ? path.endsWith('password-login')
        ? 'Die Anmeldung hat nicht geklappt. Prüfe Name und Passwort oder melde dich mit dem Passkey an.'
        : 'Die Anmeldung hat nicht geklappt.'
      : words(answer.status, detail);
  throw new ApiError(answer.status, message, detail, data ?? undefined);
}
