# torwache

Selbst betriebener Ersatz für Cloudflare Turnstile: ein kleiner Dienst in Rust mit Rechenaufgabe, einmaligen Tokens und
einem Widget ohne Framework.

**Stand: im Bau.** Fertig sind die Prüfbibliothek `crates/pruefung` und der Dienst `crates/dienst` (Pakete 1 und 2 aus dem
Konzept). Noch kein Widget, keine IP-Listen, kein Image. Testen: `cargo test --workspace`.

## Dienst

```sh
cargo build --release -p dienst          # ergibt target/release/torwache
torwache                                 # starten
torwache pruefe torwache.toml            # Datei samt Secrets prüfen, ändert nichts
torwache zeige kontakt torwache.toml     # Werte einer Einbindung mit Herkunft
```

Konfiguration je Einbindung: [beispiel/torwache.toml](beispiel/torwache.toml). `SIGHUP` lädt Datei und Secrets neu; ist
etwas falsch, gilt die letzte gute Fassung weiter und der Grund steht im Log. `SIGTERM` beendet sauber.

| Umgebung | Standard | Inhalt |
|---|---|---|
| `TORWACHE_KONFIG` | `/etc/torwache/torwache.toml` | Konfigurationsdatei |
| `TORWACHE_SCHLUESSEL_DATEI` | `/run/secrets/torwache_schluessel` | Signaturschlüssel, mindestens 32 Bytes |
| `TORWACHE_VERBRAUCH_DATEI` | `/var/lib/torwache/verbrauch` | verbrauchte Tokens, auf ein Volume |
| `TORWACHE_ADRESSE` | `0.0.0.0:8080` | API, hinter einen Reverse Proxy mit TLS |
| `TORWACHE_ZAEHLER_ADRESSE` | `127.0.0.1:8081` | `GET /zaehler`, nicht veröffentlichen |
| `TORWACHE_PROXYS` | leer | Netze, deren `X-Forwarded-For` gilt, mit Komma getrennt |

| Aufruf | Anfrage (JSON) | Antwort |
|---|---|---|
| `POST /v1/challenge` (Browser) | `sitekey`, `action`, `automation` | `challenge`, `bits` |
| `POST /v1/solve` (Browser) | `challenge`, `nonce` | `token` |
| `POST /v1/verify` (Server) | `secret`, `token`, `action` | `success`, `hostname`, `action`, `issued_at` oder `reason` |
| `GET /healthz` | | je Einbindung `ok` oder `abweichend` |

- [Konzept](KONZEPT.md)
- [Konzept als PDF](KONZEPT.pdf)

PDF neu bauen: `typst compile --root . konzept.typ KONZEPT.pdf`

Schrift: Helvetica Neue (macOS), ersatzweise [Inter](https://github.com/rsms/inter) (auf anderen Systemen vorher installieren oder mit
`--font-path <Ordner>` angeben). Code: Menlo, ersatzweise das in Typst enthaltene DejaVu Sans Mono. Warnungen zu Helvetica Neue und Menlo sind dann
normal. **Fehlt auch Inter, bleibt der Fließtext leer**, ohne Fehlermeldung.

Lizenz: AGPL-3.0-only, siehe [LICENSE](LICENSE). Cloudflare und Turnstile sind Marken ihrer Inhaber; dieses Projekt gehört nicht zu Cloudflare.
