# torwache

Konzept für einen selbst betriebenen Ersatz für Cloudflare Turnstile: ein kleiner Dienst in Rust mit Rechenaufgabe, einmaligen Tokens und
einem Widget ohne Framework.

**Stand: nur Konzept.** Es gibt noch keinen Code und nichts zum Installieren.

- [Konzept](KONZEPT.md)
- [Konzept als PDF](KONZEPT.pdf)

PDF neu bauen: `typst compile --root . konzept.typ KONZEPT.pdf`

Schrift: Helvetica Neue (macOS), ersatzweise [Inter](https://github.com/rsms/inter) (auf anderen Systemen vorher installieren oder mit
`--font-path <Ordner>` angeben). Code: Menlo, ersatzweise das in Typst enthaltene DejaVu Sans Mono. Warnungen zu Helvetica Neue und Menlo sind dann
normal. **Fehlt auch Inter, bleibt der Fließtext leer**, ohne Fehlermeldung.

Lizenz: AGPL-3.0-only, siehe [LICENSE](LICENSE). Cloudflare und Turnstile sind Marken ihrer Inhaber; dieses Projekt gehört nicht zu Cloudflare.
