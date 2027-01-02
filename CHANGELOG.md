# Was ist neu

Für Betreiber: neue Einträge oben, eine Zeile je Änderung. `./update.sh` zeigt vor der Rückfrage die Zeilen,
die das laufende Image noch nicht kennt.

- 02.01.2027: `./update.sh` bricht nicht mehr ab, wenn du eine Betriebsdatei gelöscht hast, die auch der neue Stand löscht. Nichts umzustellen.
- 30.12.2026: Die Einbau-Anleitung weist auf den Wechsel von `data-action="contact"` zu `data-action="default"` hin. Übernimm beim Ersetzen des Codes die Aktion, die dein Formularserver erwartet. Sonst kann er gültige Einsendungen abweisen.
- 30.12.2026: Die Einbau-Anleitung zeigt die verwendete Adresse und lässt bei mehreren aktiven Domains auswählen. Verwaltungsseite, API und MCP liefern denselben Einbau-Code.
- 30.12.2026: Unter „Standardwerte“ zeigt die Vorschau den wirksamen Wert schon vor dem Speichern, auch beim Zurücksetzen auf die Voreinstellung.
- 30.12.2026: `./setup.sh --mode swarm --dry-run` zeigt den Plan jetzt ohne Docker und ohne Swarm-Manager und ändert im Betriebsordner nichts, auch mit `--restore` (vorher wurden Schlüssel und `.env` aus der Sicherung kopiert). Nichts umzustellen.
- 30.12.2026: Verwaltungsseite: Bei „12 Monate“ zählen die Übersicht und gelöschte Eingangswege genau die im Verlauf gezeigten Monate. Auch die Abweisungsdetails eines gelöschten Eingangswegs reichen bis zum Löschtag.
- 30.12.2026: Verwaltungsseite: Unter „Standardwerte“ bleibt der Änderungsverlauf auch nach vielen Änderungen an Eingangswegen sichtbar.
- 30.12.2026: Verwaltungsseite: Die Einbau-Anleitung erklärt `data-form`, mit dem jedes Formular unter „Woher die Abweisungen kommen“ seinen Namen bekommt. Nichts umzustellen.
- 26.12.2026: Sicherheit: Die Anmeldung per Passkey ist robuster, wenn viele Anmeldungen zugleich begonnen werden. Nichts umzustellen.
- 25.12.2026: Verwaltungsseite: Jeder Eingangsweg zeigt unter „Woher die Abweisungen kommen“, von welcher Website, welchem Formular und bei welchem Schritt abgewiesen wurde. Nichts umzustellen.
- 24.12.2026: Abweisungen lassen sich je Website, Formular und Schritt abfragen (API `/admin/v1/rejections`, MCP `get_rejections`). Formulare bekommen dafür optional `data-form`; ohne Angabe ändert sich nichts. Automatische Wiederholungen des Widgets zählen nur noch einmal als abgewiesen.
- 24.12.2026: Sicherheit: ein Sonderzeichen in `X-Forwarded-For` versteckt die Besucheradresse nicht mehr (betraf nur Proxys, die den Wert anhängen statt ersetzen). Nichts umzustellen.
- 24.12.2026: Passwort-Anmeldung: gleichzeitige Versuche werden gebremst (auch dann höchstens 5 Fehlversuche je Name in 5 Minuten, höchstens 2 Prüfungen auf einmal), damit niemand schneller raten oder dem Dienst den Speicher füllen kann. Nichts umzustellen.
- 24.12.2026: Verwaltungsseite: Änderungen aus einem früheren Jahr zeigen das Jahr mit an.
- 24.12.2026: Verwaltungsseite: beim Seitenwechsel springt der Fokus auf die Überschrift, der Verlauf lässt sich mit den Pfeiltasten lesen, eine misslungene Vorprüfung hat „Erneut versuchen“, getippte Ausnahmen gehen nicht ohne Rückfrage verloren.
- 23.12.2026: Verwaltungsseite: Einbau-Code bricht um statt abgeschnitten zu sein, falsche Eingaben stehen am Feld, ungespeicherte Änderungen überstehen eine Abmeldung, eigene Rückfrage beim Verlassen, schmale Speichern-Leiste auf niedrigen Bildschirmen, fehlgeschlagenes Speichern lässt sich wiederholen, „Zurück“ verwirft keinen einmal gezeigten Schlüssel.
- 24.12.2026: Gelöschte Eingangswege stehen 13 Monate als „Gelöscht“ in der Übersicht, mit Statistik und Änderungen (auch in API und MCP unter `removed`). Nichts umzustellen.
- 24.12.2026: Verwaltungsseite näher an der Designsprache: die Zahlen eines Eingangswegs stehen dreigeteilt unter seinem Namen, die IP-Listen zeigen ihren Stand rechts. Nichts umzustellen.
- 23.12.2026: Verwaltungsseite auf Handy und Tablet leichter zu bedienen: größere Tippflächen, das Feld „Ausnahmen“ ist auf dem Tablet wieder nutzbar, Einbau-Code und DNS-Einträge sind lesbar.
- 23.12.2026: Die Verwaltungsseite bewegt sich wie die Designsprache (Dialog von rechts, Siegel öffnet, schließt und wandert, Zahlen zählen mit); bei „weniger Bewegung“ steht alles sofort. Tageswerte im Verlauf lassen sich antippen. Nichts umzustellen.
- 23.12.2026: Die Verwaltungsseite sieht neu aus (Siegel je Eingangsweg, grünes Papier, eigene Schriften, Verlauf als Linienband, hell und dunkel). Alle Funktionen und Texte bleiben; nichts umzustellen.
- 23.12.2026: Das Widget zeigt jetzt ein Siegel im Absendeknopf des Formulars. Es nimmt die Textfarbe des Knopfs an, lässt sich über `.torwache-seal` gestalten und mit `data-seal="off"` je Formular ausblenden.
- 23.12.2026: Neu: Verwaltungsseite im Browser (Anmeldung per Passkey, installierbar). Einschalten mit `TORWACHE_ADMIN_ORIGIN`, im Swarm fragt `deploy/swarm/setup.sh` danach; siehe `docs/deployment.md`, „Verwaltungsseite öffnen“.
- 23.12.2026: Swarm wird wie jedes Server-Projekt eingerichtet (`deploy/swarm/setup.sh`), geändert (`deploy/swarm/settings.sh`) und aktualisiert (`deploy/swarm/update.sh`; `./update.sh` ruft es auf). `.env` nennt dann `TORWACHE_IMAGE_TAG`; einen Port öffnet nur `TORWACHE_PORT`. Auf dem Swarm-Knoten braucht es jetzt `bash` und `curl`. Images heißen jetzt `sha-<commit>`, `latest` und bei Versionen `x.y.z`.
- 22.12.2026: Verwaltungsseite: „Hinweis nach der Prüfung“ lässt sich unter „Standardwerte“ und je Eingangsweg umschalten und zurücksetzen.
- 22.12.2026: Die Rechenaufgabe ist vierfach so schwer (18 statt 16 Bit), das Widget rechnet dafür schneller; kein Zuschlag führt über 22 Bit. Wer `pow.bits` gespeichert hat (auch aus der alten Beispieldatei), ändert den Wert über API oder MCP. Ohne JIT (Sperrmodus) dauert die Prüfung länger.
- 22.12.2026: Zeigt ein CNAME auf das falsche Ziel, nennt die Domain-Prüfung den CNAME und was zu ändern ist, statt A- oder AAAA-Einträge des fremden Ziels.
- 22.12.2026: Wer den früheren Einbau-Code aus der Anleitung nutzt, entfernt `data-status="visible"` aus dem Formular; sonst wirkt `done_message = "off"` dort nicht.
- 22.12.2026: Versand, der sich über den Tag verteilt (unter 100 je Stunde), wird jetzt auch gemeldet: ab 300 Prüfungen in 24 Stunden und dem Dreifachen eines üblichen Tages. `surge` nennt dazu die Breite des Zeitraums (`hours`).
- 22.12.2026: Ein CNAME auf den Servernamen besteht die Domain-Prüfung auch, wenn dieser wechselnde Adressen liefert (Round Robin, DynDNS).
- 22.12.2026: „Abgewiesen“ in der Statistik (auch API und MCP) zählt jetzt alle Gründe, auch „zu schnell“ und „falsche Lösung“; die Zahl kann dadurch höher sein als vorher.
- 22.12.2026: `recovery-link`: Mit dem bisherigen Namen kommt der neue Passkey zum eigenen Zugang.
- 22.12.2026: Eigene Domains: `./setup.sh --public-host` oder `--public-ips` gibt dem Server seine Adresse; die Verwaltungsseite fragt vor der ersten Domain nach.
- 22.12.2026: Verwaltungsseite im Browser: Eingangswege mit Vorschau, Schlüssel, Statistik, Zugänge. Einschalten
  mit `./setup.sh --admin-url` oder `TORWACHE_ADMIN_ORIGIN` in `.env`.
- 22.12.2026: Passkey verloren? Der Befehl dafür steht in `docs/deployment.md`.
- 22.12.2026: „Sicherheitsprüfung abgeschlossen“ lässt sich in den Einstellungen abschalten (`done_message = "off"`, für alle oder je Einbindung). Vor einem Rückweg auf ein älteres Image den Wert zurücknehmen (`{"done_message": null}`), sonst startet dieses nicht.
- 22.12.2026: Hat der Servername keinen A- oder AAAA-Eintrag, sagt die Domain-Prüfung genau das, statt `TORWACHE_PUBLIC_HOST` zu verlangen.
- 22.12.2026: Der Hinweis zu einem früher gespeicherten falschen Host oder Sitekey (Feld `problem`) ist ganz deutsch und nennt die Einbindung.
- 22.12.2026: Nur bei `raise`: Schickt eine IP-Liste insgesamt sehr viele Anfragen, wird die Prüfung für ihre Adressen noch schwerer (4 statt 2 Bit).
- 22.12.2026: Das Widget meldet auch ein Chrome ohne Fenster, das sein Automatisierungs-Merkmal versteckt (nur ein Hinweis).
- 22.12.2026: Wer von einer Adresse 512 Prüfungen in einer Stunde holt (vierfaches `slow_at`), rechnet schwerer, auch knapp unter der 5-Minuten-Grenze. Die Adresse bleibt dafür bis zu eine Stunde im Speicher.
- 22.12.2026: Ungewöhnlich viele Prüfungen eines Eingangswegs (verteilter Versand) stehen in Statistik (auch auf der Übersicht der Verwaltungsseite) und Log.
- 22.12.2026: „Was ist neu“ bleibt auf Systemen mit BusyBox nicht mehr leer; keine englischen Compose-Hinweise mehr, wenn das Ersetzen scheitert.
- 22.12.2026: Im Swarm hängen `restore.sh` und `update.sh` nach einem gescheiterten Rückweg nicht mehr.
- 22.12.2026: Eine Domain nur mit AAAA-Eintrag wird nicht mehr aktiv, wenn sich die IPv4-Adresse des Servers gerade nicht nachschlagen lässt.
- 22.12.2026: Scheitert beim Prüfen einer Domain nur eine einzelne DNS-Abfrage zum Servernamen, bleibt die aktive Domain aktiv.
- 22.12.2026: Scheitert der Rückweg an einer neueren Datenbank, nennt `update.sh` die Sicherung von vor dem Update.
- 22.12.2026: Viele Anfragen von einer Adresse sperren niemanden mehr aus, die Prüfung wird nur schwerer. Die Einstellung `reject_at` heißt jetzt `slow_at`.
- 22.12.2026: `update.sh` zeigt vor der Rückfrage, was die neue Version bringt.
- 22.12.2026: Eigene Domains: eintragen, DNS-Einträge ansehen und prüfen; ausgeliefert werden nur aktive.
- 22.12.2026: Anmeldung mit Passkey über die Verwaltung, als Vorarbeit für die Oberfläche im Browser.
- 22.12.2026: Einrichten, Aktualisieren, Sichern und Prüfen mit Skripten im Branch `deploy`.
