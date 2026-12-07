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
  (`liste.rs`), Einstellungen je Einbindung (`einstellungen.rs`).

Noch offen für den Dienst (Paket 2): HTTP-API, `Origin` gegen `hosts` prüfen, Raten und
`rate_limited`, Zuschlag-Bits und Ausnahmeliste anwenden, Zufall und Uhr liefern,
Verbrauchsliste hinter eine Sperre legen, `pruefe` und `zeige`.

## Prüfen
```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
