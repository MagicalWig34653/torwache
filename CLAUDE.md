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

## Aufbau
- `crates/verification`: Bibliothek ohne Netzwerk: Aufgabe, Lösung, Token (`lib.rs`), Verbrauchsliste
  (`used_list.rs`), Einstellungen je Einbindung (`settings.rs`), IP-Listen prüfen und nachschlagen (`ip_list.rs`).
- `crates/service`: Programm `torwache`: Kern mit gestellter Uhr (`lib.rs`), Rate (`rate.rs`), HTTP (`http.rs`),
  `show.rs`, IP-Listen laden und ablegen (`ip_lists.rs`), Start und Signale (`main.rs`). Bedienung in `README.md`.
- `example/torwache.toml`: Beispiel, das der Dienst jetzt lädt; der Fehlalarm-Test läuft mit jeder Beispieldatei.
- `crates/verification/widget/api.js`: Widget mit Worker, als `verification::WIDGET` im Dienst und für Gastsysteme.
- `browser/`: Turnstile-Beispielseite und lokale Playwright-Tests gegen den echten Dienst (siehe README).

Noch offen: Image (5), Einbettung (6), Newsletter-Pilot, Eigenbetrieb mit DB und PWA (7); Reihenfolge in `KONZEPT.md` Abschnitt 15.

## Prüfen
```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
