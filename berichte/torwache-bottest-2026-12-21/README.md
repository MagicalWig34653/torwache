# Lokaler Prüfbericht vom 21. Dezember 2026

**Ergebnis.** Auf der Newsletter-Testseite nahm der Server in beiden Profilen die reguläre
Anmeldung aus Chromium an. Ohne Antwort des Widgets lehnte die Testseite beide Anfragen mit
HTTP 412 ab. Die strengere Einstellung beanspruchte in der Stichprobe mehr Browser-CPU.
Die Messung reicht weder für eine Erkennungsquote noch für eine Änderung der Standardwerte.

## Messung am Release-Build

Pro Profil lief eine neue Instanz auf dem eigenen Rechner mit eigener SQLite-Datenbank.
Formular und Dienst lauschten auf freien Loopback-Ports. Die Testseite leitete die eingebetteten
Widget-Aufrufe lokal weiter und prüfte das Ergebnis einschließlich Host und Aktion.
Es wurden keine Nachrichten verschickt. Externe Listenquellen waren ausgeschaltet.
Die Rate blieb aktiv, die Mindestzeit betrug 1,5 Sekunden. Umgebung war macOS auf ARM64,
Chromium 159 mit Playwright 1.65.1, Fenster 390 × 844 CSS-Pixel.

| Profil | Aufgabe laut Dienst | Ohne Token | Reguläre Anmeldung | Bis bereit | Browser-CPU bis bereit |
| --- | ---: | --- | --- | ---: | ---: |
| Standard, Automatisierung zählen | 16 Bit | abgewiesen, 412 | angenommen | 1.830 ms | 414 ms |
| Strenger, 17 Bit und Automatisierung erschweren | 19 Bit | abgewiesen, 412 | angenommen | 2.315 ms | 2.363 ms |

Je Profil eine Beobachtung. Die Zeit läuft ab Navigation bis zum gefüllten Antwortfeld.
Die CPU-Zeit ist die Summe der Differenzen aus Chromiums Prozessstatistik im selben Zeitraum,
einschließlich Seitenaufbau. Neu erschienene Prozesse zählen ab Start, inzwischen beendete
Prozesse fehlen. Parallele Arbeit kann mehr CPU-Zeit als verstrichene Zeit beanspruchen.
Server und anschließender Versand sind ausgenommen. Der Rechenaufwand schwankt je Aufgabe.
Die beiden Zahlenpaare lassen sich daher nicht als durchschnittliche Kosten verallgemeinern.

## Umfang und Grenzen

Nur die ersten beiden Zeilen stammen aus der Release-Messung. Die übrigen Belege sind
bestehende Funktionstests oder ausdrücklich als nicht gemessen gekennzeichnet.
Für diese Fälle liegen keine CPU-Messungen pro Anmeldung vor.

| Fall | Beobachtung und Beleg |
| --- | --- |
| HTTP ohne JavaScript | Die Testseite weist einen POST ohne Widget-Antwort ab. Das ist eine einzelne Negativprobe. |
| Unverändertes Headless-Chromium | In beiden Profilen angenommen. Das strengere Profil gab eine aufwendigere Aufgabe aus. |
| Stealth-Headless | Nicht simuliert. |
| Nativer Löser ohne Browser | Kein eigenständiger Bot oder Leistungsvergleich. |
| Erneute Tokenverwendung | Der [Diensttest](../../crates/service/tests/e2e.rs) bestätigt die Ablehnung mit `used`, auch nach Neustart. |
| Weitergabe zwischen Formularen oder Sites | Die [Protokolltests](../../crates/verification/tests/flow.rs) bestätigen `wrong_action` und `bad_secret` für die jeweiligen Testvektoren. Kein vollständiger Transfer zwischen zwei Websites gemessen. |
| Zu frühe Lösung | Der feste [Testvektor](../../testvectors/protocol.json) ergibt `too_early`. |
| Viele Anmeldungen von einer IP | Der Diensttest zur Rate bestätigt HTTP 429 mit `rate_limited` bei abgesenkten Testgrenzen. Kein Massenversand. |
| Verteilte Adressen und Listen | [Lokale Testlisten](../../crates/service/tests/ip_lists.rs) prüfen Zählen und Erschweren sowie gemeinsame Treffer für Tor, Rechenzentren und Spamhaus DROP. Keine verteilte Simulation. |
| Menschenähnliches Timing | Der [Browsertest](../../browser/widget.spec.mjs) prüft die Versandbereitschaft nach normalem Tippen. Keine Messung einer Bot-Erkennung. |
| Mischverkehr mit echten Menschen | Keine Teilnehmerstudie. Im [Fehlalarmtest](../../crates/service/tests/false_positive.rs) wurden mit den Standardwerten alle 160 simulierten regulären Vorgänge angenommen (20 Besucher × 4 Zeitpunkte × 2 Neustartvarianten). Daraus folgt keine reale Fehlalarmquote. |

## Empfehlungen und Folgepunkte

1. **Schutzwirkung getrennt von Rechenaufwand beurteilen.** Der reguläre automatisierte Browser
   konnte sich auch im strengeren Profil anmelden. Das entspricht dem Verhalten von `raise`.
   Eine erfolgreich abgeschlossene Prüfung allein belegt keine menschliche Eingabe.
2. **Kosten auf schwächeren Geräten prüfen.** Vor einer Verschärfung wiederholte reguläre
   Anmeldungen auf den Zielgeräten messen und Wartezeiten samt Abbrüchen auswerten.
   Bis dahin die Standardwerte beibehalten.
3. **Fehlalarme im Pilotbetrieb erfassen.** Die künstlichen Besucher decken keinen realen
   Mischverkehr ab. Vor einer Entscheidung über strengere Listenregeln die Ablehnungsgründe
   und erfolgreiche Wiederholungen getrennt betrachten.

## Lokal nachprüfen

Im Repository mit installierter Rust-Toolchain, Node und Playwright-Browsern ausführen.
Die Installation der Abhängigkeiten kann Internetzugang benötigen. Die Prüfungen selbst
brauchen keine externen Dienste.

```sh
cargo build --locked --release -p service
cargo test --locked --workspace
cd browser
npm ci
npx playwright install chromium
RELEASE_SIGNUP=1 npm test -- --project=chromium signup.spec.mjs
```

Der [Anmeldetest](../../browser/signup.spec.mjs) startet und beendet beide Instanzen selbst.
Er gibt die Messwerte für den aktuellen Lauf aus. Mit `SHOTS` als Zielordner entstehen
zusätzlich Bilder vor und nach dem Absenden. Die [Testseite](../../browser/newsletter.html)
verwendet das gemeinsame Widget unter den Pfaden der Newsletter-Einbettung.
