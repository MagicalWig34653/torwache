# Pflege-Runde 21.12.2026 (nur lesen und planen)

Stand: `main` bei 62957a4, `cargo test --workspace` grün. Geprüft: Entflechten-Analyse (versteckte und unnötige Kopplung,
Überflüssiges, Sonderfälle), Überflüssiges-Audit, ein Durchlauf als Betreiber und als Besucher gegen den echten Dienst
(lokal, eigene Datenbank, Wegwerf-Verzeichnis). Bewusste Entscheidungen aus `entscheidungen.md` sind keine Befunde.

## Lösungen (über den Befunden)

| Nr. | Lösung | Nutzen | Risiko | Sichtbar? |
|---|---|---|---|---|
| 1 | Konzept auf den Stand der Datenbank bringen, PDF neu | eine Wahrheit statt zwei | klein | nein (Doku) |
| 2 | Ein Zustand je Einbindung (`ok`/`weakened`/`off`/`secret_missing`) und eine Liste-Stand-Abbildung | Zustand nur an einer Stelle zu ändern | klein | nein |
| 3 | Hosts und Sitekey beim Speichern prüfen | Fehler beim Anlegen statt stiller Ablehnung aller Besucher | klein | ja: klare Fehlermeldung |
| 4 | Warnung, wenn `X-Forwarded-For` von einem nicht eingetragenen Proxy kommt | Fehlalarm-Budget: sonst zählt die Rate alle Besucher als einen | klein | Log |
| 5 | Widget-Skript cachebar ausliefern | weniger Daten je Seitenaufruf | klein | Header |
| Idee | Öffentliches `/healthz` nur noch „ok“ oder 503, Einzelheiten über die Verwaltung | keine Namen und Schwächen für Fremde | mittel | ja |

## Befunde

**Doppelte Wahrheit (Lösung 1)**
- `KONZEPT.md` Abschnitt 2 „keine Datenbank“, Verbrauchsdatei, Datenmodell „Es gibt keine Datenbank“ (Abschnitt 6, Zeile 232),
  Abschnitt 11 „Verbrauchsdatei“, Abschnitt 13 „Fertig sind die Pakete 1 bis 3“ mit „Datei, Prüfen, Neuladen, `show`“,
  Abschnitt 15 „Paket 5 … noch ohne Datenbank“ und „Abschnitt 2 gilt bis dahin“: Code, ADRs und README sind weiter (SQLite,
  API und MCP, Statistik, Image, `deploy`). `KONZEPT.pdf` wird aus derselben Datei gebaut und ist damit gleich veraltet.

**Zustand dreifach (Lösung 2)**
- `guard.rs` `Guard::health` (`off`/`weakened`/`ok`), `manage.rs` `view` (dieselbe Tabelle plus `secret_missing`),
  `lib.rs` `Service::health` (legt `secret_missing` darüber). Ein neuer Zustand verlangt drei Änderungen; `Guard::warnings`
  führt eine vierte Tabelle der abgeschalteten Teile.
- Der Stand der IP-Listen wird zweimal in JSON gebaut: `http.rs` `healthz` und `manage.rs` `overview`.
- `mcp.rs`: Werkzeugliste (`tools()`) und Verteiler (`call()`) sind getrennt; der letzte Zweig `_ =>` ruft stillschweigend die
  Statistik auf, ein Werkzeug ohne Zweig liefe also in die Statistik. `tools()` wird je Aufruf zweimal gebaut.

**Fehler (Lösung 3, am echten Dienst belegt)**
- `settings.rs:391` prüft bei `hosts` nur „nicht leer“. `https://www.example.org`, `www.example.org:8443`,
  `www.example.org/pfad`, `*.example.org` und `WWW.Example.org.` werden gespeichert, `healthz` meldet `ok`, aber
  `guard.rs` `allows` vergleicht mit dem Hostnamen aus `Origin` ohne Schema und Port: jede Aufgabe endet mit 403 `bad_origin`.
  Der Betreiber merkt es erst an der Statistik oder an Besuchern. Gleiches Muster beim `sitekey`: `"a b\n"` wird angenommen,
  obwohl er öffentlich im HTML steht.

**Fehlalarm-Risiko (Lösung 4, am echten Dienst belegt)**
- `http.rs` `visitor` beachtet `X-Forwarded-For` nur von Proxys aus `TORWACHE_PROXIES`; Standard ist leer (`stack.yml`:
  `${TORWACHE_PROXIES:-}`). Ohne Eintrag hinter dem Reverse Proxy sieht der Dienst nur die Proxy-Adresse. Versuch: 135 verschiedene
  Besucher per `X-Forwarded-For`, 9 bekamen 429, ohne jede Meldung im Log. Mit Standardwerten (`reject_at` 128 in 300 s) würde
  die ganze Website gedrosselt.

**Unnötig geladen (Lösung 5)**
- `http.rs` `api`: `no_store` liegt auf allen Wegen, auch auf `/turnstile/v0/api.js` (8,8 KB, ohne ETag). Jeder Seitenaufruf
  lädt das Skript neu.

**Öffentliche Gesundheit (Idee)**
- `GET /healthz` gehört zum öffentlichen Router und nennt Einbindungsnamen, `weakened`/`off`/`secret_missing` und die Alter der
  Listen. Das ist Entscheidung 10 im Konzept, nicht ein Versehen; ob es so bleiben soll, entscheidet Lino. Der Docker-Healthcheck
  und die Tests lesen diesen Weg.

**Artefakte (direkt behoben)**
- `publish.yml`: `digest-*` ohne `retention-days`; jetzt `retention-days: 1`. Das Artefakt wird im Job `manifest` geladen, bleibt
  also ohne `continue-on-error`.

## Später (nicht als Karte)

- Drei IP-Listen stehen an etwa acht Stellen (Einstellungen, `list_counters`, `list_hits`, `values`, `KINDS`, MCP-Text, README).
  Bei drei bekannten Listen kein Grund zum Umbau.
- `settings.rs` `toml_error` und `short_or_table` samt `manage.rs` `write_out` dienen der Datei, die nur noch einmal gelesen wird.
  Erst anfassen, wenn die Startdatei ersetzt wird.
- Widget: bei 429 und 403 gleiche Meldung „klappt gerade nicht“ wie bei einem Ausfall; `Retry-After` wird nicht gelesen. Selten,
  da abgelehnte Aufgaben nicht zählen.
- Texte im Widget nur Deutsch (`status.lang = "de"`), keine `data-language`. Bei englischen Seiten nötig.
- Statistik: `rejected` zählt nur die Prüfung (`verification` minus `ok`); `rate_limited` und `bad_origin` stehen nur in `totals`.
  Für die Angriffs-Sicht der PWA klären, bevor sie die Kopfzahl zeigt.
