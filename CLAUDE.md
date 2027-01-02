# torwache

Eigener Ersatz für Cloudflare Turnstile in Rust. Maßgeblich: `KONZEPT.md` (Pakete in Abschnitt 13)
und `docs/entscheidungen.md` (zuerst lesen, neue Entscheidungen dort nachtragen).

## Leitplanken
- Das Repository ist **öffentlich**: nichts Kundenspezifisches, keine Geheimnisse, nur erfundene Namen
  (`example.org`). Der Schlüssel in `testvectors/` ist ein reiner Testwert.
- Kein Deploy. Ein neues GHCR-Paket nur mit ausdrücklichem Ja.
- Kein fremder Code. IP-Listen nie ins Repository oder Image.
- Test zuerst. Die Vektoren in `testvectors/` gelten für Rust und Widget gemeinsam.

- Code ist nur Englisch (Namen, Schlüssel, Logs, Kommentare); Deutsch nur in Doku und Besuchertexten.
- Ändert sich für Betreiber etwas, kommt eine Zeile oben in `CHANGELOG.md` (liegt im Image, `update.sh` zeigt sie).

## Aufbau
- `crates/verification`: der Kern ohne Netzwerk und Datenbank: Aufgabe, Lösung, Token (`lib.rs`), Ablauf mit
  Rate, IP-Listen und Zählen (`guard.rs`, `rate.rs`), Einstellungen je Einbindung (`settings.rs`), IP-Listen
  (`ip_list.rs`). Gastsysteme bringen einen `Store` mit (Token verbrauchen, Zahlen ablegen).
- `crates/service`: Programm `torwache` um den Kern: Start und Secrets (`lib.rs`, `main.rs`), SQLite (`db.rs`),
  öffentliche HTTP-Wege (`http.rs`), Verwaltung (`manage.rs`, je Vorgang ein Weg) mit API (`admin.rs`) und MCP
  (`mcp.rs`), IP-Listen laden und ablegen (`ip_lists.rs`). Bedienung in `README.md`.
- `example/torwache.toml`: Beispiel, das eine neue Datenbank übernimmt; der Fehlalarm-Test läuft mit jeder
  Beispieldatei.
- `crates/verification/widget/api.js`: Widget mit Worker, als `verification::WIDGET` im Dienst und für Gastsysteme.
- `deploy/`: Betriebsdateien, die `deploy/branch/update.sh` in den Branch `deploy` schreibt: Stack, `setup.sh`,
  `update.sh` (mit `files.sh` für das Holen), `backup.sh`, `restore.sh`, `healthcheck.sh`, gemeinsam `lib.sh`
  (alles POSIX-sh). Swarm wie die Todolino-Vorlage (bash): `deploy/swarm/` (`setup.sh`, `settings.sh`, `update.sh`,
  `stack.yaml`), `scripts/swarm-deploy.sh` (einziger Weg zum Ausrollen), `.env.example`, `docs/BETRIEB.md`.
  Tests: `tests/operations.sh` (Compose), `tests/swarm.sh`, `tests/dry-run.sh` (ohne Docker); `shellcheck -x deploy/*.sh deploy/branch/*.sh deploy/swarm/*.sh scripts/*.sh tests/*.sh`.
- `frontend/`: Verwaltungsseite (Vite, Svelte, Tailwind); `npm run check && npm run build` **vor** `cargo build`, denn
  `crates/service/build.rs` bettet `frontend/dist` ein.
- `browser/`: Turnstile-Beispielseite und lokale Playwright-Tests gegen den echten Dienst, `admin.spec.mjs` für die
  Verwaltungsseite (`SHOTS=<ordner>` speichert Bildschirmfotos; siehe README).

Noch offen: Newsletter-Pilot; Reihenfolge in `KONZEPT.md` Abschnitt 15.

## Prüfen
```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
