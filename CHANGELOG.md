# Was ist neu

Für Betreiber: neue Einträge oben, eine Zeile je Änderung. `./update.sh` zeigt vor der Rückfrage die Zeilen,
die das laufende Image noch nicht kennt.

- 22.12.2026: Die Rechenaufgabe ist vierfach so schwer (18 statt 16 Bit), das Widget rechnet dafür schneller; kein Zuschlag führt über 22 Bit. Wer `pow.bits` gespeichert hat (auch aus der alten Beispieldatei), ändert den Wert über API oder MCP. Ohne JIT (Sperrmodus) dauert die Prüfung länger.
- 22.12.2026: „Was ist neu“ bleibt auf Systemen mit BusyBox nicht mehr leer; keine englischen Compose-Hinweise mehr, wenn das Ersetzen scheitert.
- 22.12.2026: Im Swarm hängen `restore.sh` und `update.sh` nach einem gescheiterten Rückweg nicht mehr.
- 22.12.2026: Scheitert beim Prüfen einer Domain nur eine einzelne DNS-Abfrage zum Servernamen, bleibt die aktive Domain aktiv.
- 22.12.2026: Scheitert der Rückweg an einer neueren Datenbank, nennt `update.sh` die Sicherung von vor dem Update.
- 22.12.2026: Viele Anfragen von einer Adresse sperren niemanden mehr aus, die Prüfung wird nur schwerer. Die Einstellung `reject_at` heißt jetzt `slow_at`.
- 22.12.2026: `update.sh` zeigt vor der Rückfrage, was die neue Version bringt.
- 22.12.2026: Eigene Domains: eintragen, DNS-Einträge ansehen und prüfen; ausgeliefert werden nur aktive.
- 22.12.2026: Anmeldung mit Passkey über die Verwaltung, als Vorarbeit für die Oberfläche im Browser.
- 22.12.2026: Einrichten, Aktualisieren, Sichern und Prüfen mit Skripten im Branch `deploy`.
