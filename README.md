# torwache

Selbst betriebener Ersatz für Cloudflare Turnstile: ein kleiner Dienst in Rust mit Rechenaufgabe, einmaligen Tokens und
einem Widget ohne Framework.

**Stand: im Bau.** Fertig sind die Prüfbibliothek `crates/verification`, der Dienst `crates/service` und die offenen IP-Listen
(Pakete 1 bis 3 aus dem Konzept). Noch kein Widget, kein Image. Testen: `cargo test --workspace`.

## Dienst

```sh
cargo build --release -p service         # ergibt target/release/torwache
torwache                                 # starten
torwache check torwache.toml             # Datei samt Secrets prüfen, ändert nichts
torwache show contact torwache.toml      # Werte einer Einbindung mit Herkunft
```

Konfiguration je Einbindung: [example/torwache.toml](example/torwache.toml). `SIGHUP` lädt Datei und Secrets neu; ist
etwas falsch, gilt die letzte gute Fassung weiter und der Grund steht im Log. `SIGTERM` beendet sauber.

| Umgebung | Standard | Inhalt |
|---|---|---|
| `TORWACHE_CONFIG` | `/etc/torwache/torwache.toml` | Konfigurationsdatei |
| `TORWACHE_KEY_FILE` | `/run/secrets/torwache_key` | Signaturschlüssel, mindestens 32 Bytes |
| `TORWACHE_USED_FILE` | `/var/lib/torwache/used` | verbrauchte Tokens, auf ein Volume |
| `TORWACHE_ADDRESS` | `0.0.0.0:8080` | API, hinter einen Reverse Proxy mit TLS |
| `TORWACHE_COUNTERS_ADDRESS` | `127.0.0.1:8081` | `GET /counters`, nicht veröffentlichen |
| `TORWACHE_PROXIES` | leer | Netze, deren `X-Forwarded-For` gilt, mit Komma getrennt |
| `TORWACHE_LIST_DIR` | `/var/lib/torwache/lists` | geladene IP-Listen, auf ein Volume |
| `TORWACHE_LIST_TOR` | Tor Project | Adressen der Liste, mit Komma getrennt, oder `off` |
| `TORWACHE_LIST_SPAMHAUS_DROP` | Spamhaus DROP und DROPv6 | ebenso |
| `TORWACHE_LIST_DATACENTER` | X4BNet `output/datacenter` | ebenso |

| Aufruf | Anfrage (JSON) | Antwort |
|---|---|---|
| `POST /v1/challenge` (Browser) | `sitekey`, `action`, `automation` | `challenge`, `bits` |
| `POST /v1/solve` (Browser) | `challenge`, `nonce` | `token` |
| `POST /v1/verify` (Server) | `secret`, `token`, `action` | `success`, `hostname`, `action`, `issued_at` oder `reason` |
| `GET /healthz` | | je Einbindung `ok` oder `weakened` (Mindestalter oder Rate aus); unter `ip_lists` je Liste Stand, Alter, Einträge |

## IP-Listen

Der Dienst lädt die Listen selbst (Tor stündlich, die anderen täglich) und behält sie nur auf seinem Volume. Eine neue
Fassung gilt erst nach der Prüfung, sonst bleibt die letzte gute; nach 7 Tagen ohne neue Fassung zählt die Liste nicht.

**Die Listen sperren nie.** Je Einbindung stellt man in der Konfigurationsdatei ein, was ein Treffer bewirkt:

| `ip_lists.tor`, `.spamhaus_drop`, `.datacenter` | Wirkung |
|---|---|
| `"off"` | nicht ausgewertet, nicht gezählt |
| `"count"` (Standard) | nur gezählt |
| `"raise"` | gezählt, die Aufgabe bekommt 2 Bit mehr |

Eigene Adressen (z. B. das Büro) stehen in `exempt_ips`; für sie zählt keine Liste und keine Rate. Wird eine Liste
mit `off` nicht geladen, darf die Datei sie nicht einschalten.

Die Zahlen stehen unter `GET /counters`, je Einbindung: `tor_hit` (Aufgaben von der Liste), `tor_raised` (davon
erschwert), `tor_solve_hit` (Lösungen von der Liste), ebenso für `spamhaus_drop` und `datacenter`. Sie enthalten keine
IP-Adressen und beginnen nach einem Neustart bei null. Spamhaus DROP: © The Spamhaus Project SLU;
die ©-Zeile mit Datum bleibt in der abgelegten Datei. Weitere Quellen und Bedingungen: [NOTICE](NOTICE).

- [Konzept](KONZEPT.md)
- [Konzept als PDF](KONZEPT.pdf)

PDF neu bauen: `typst compile --root . konzept.typ KONZEPT.pdf`

Schrift: Helvetica Neue (macOS), ersatzweise [Inter](https://github.com/rsms/inter) (auf anderen Systemen vorher installieren oder mit
`--font-path <Ordner>` angeben). Code: Menlo, ersatzweise das in Typst enthaltene DejaVu Sans Mono. Warnungen zu Helvetica Neue und Menlo sind dann
normal. **Fehlt auch Inter, bleibt der Fließtext leer**, ohne Fehlermeldung.

Lizenz: AGPL-3.0-only, siehe [LICENSE](LICENSE). Cloudflare und Turnstile sind Marken ihrer Inhaber; dieses Projekt gehört nicht zu Cloudflare.
