# torwache

Eigener Ersatz für Cloudflare Turnstile in Rust. Maßgeblich: `KONZEPT.md` (Pakete in Abschnitt 13)
und `docs/entscheidungen.md` (zuerst lesen, neue Entscheidungen dort nachtragen).

## Leitplanken
- Das Repository ist **öffentlich**: nichts Kundenspezifisches, keine Geheimnisse, nur erfundene Namen
  (`example.org`). Der Schlüssel in `testvektoren/` ist ein reiner Testwert.
- Kein Deploy. Ein neues GHCR-Paket nur mit ausdrücklichem Ja.
- Kein fremder Code. IP-Listen nie ins Repository oder Image.
- Test zuerst. Die Vektoren in `testvektoren/` gelten für Rust und Widget gemeinsam.

## Aufbau
- `crates/pruefung`: Bibliothek ohne Netzwerk: Aufgabe, Lösung, Token (`lib.rs`), Verbrauchsliste
  (`liste.rs`), Einstellungen je Einbindung (`einstellungen.rs`), IP-Listen prüfen und nachschlagen (`ip_list.rs`).
- `crates/dienst`: Programm `torwache`: Kern mit gestellter Uhr (`lib.rs`), Rate (`rate.rs`), HTTP (`http.rs`),
  `zeige.rs`, IP-Listen laden und ablegen (`ip_lists.rs`), Start und Signale (`main.rs`). Bedienung in `README.md`.
- `beispiel/torwache.toml`: Beispiel, das der Dienst jetzt lädt; der Fehlalarm-Test läuft mit jeder Beispieldatei.

Noch offen: Widget mit Browsertests (Paket 4), Image (Paket 5).

## Prüfen
```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
