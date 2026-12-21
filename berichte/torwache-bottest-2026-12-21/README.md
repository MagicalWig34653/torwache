# Bot-Simulation vom 21. Dezember 2026

**Torwache hält einfache Bots, sofortiges Absenden und wiederverwendete Prüfungen ab. Ein Programm, das
die Aufgabe selbst rechnet und die Mindestzeit abwartet, kommt durch.** Das strengere Profil macht das
teurer, verhindert es aber nicht. Ein einzelner Massenversender wird nach 127 Anmeldungen in fünf Minuten gestoppt.
Besucher am selben Anschluss sind dann mit ausgesperrt.

## Selbst ausführen

Auf macOS oder Linux mit Rust stable, Node 24 und npm im Repository starten.
Die Installation der Abhängigkeiten kann Internetzugang benötigen.

```sh
cd browser
npm ci
npx playwright install chromium
npm run check:local
```

Der letzte Befehl dauert etwa drei Minuten. Danach **`browser/local-results/report.html`** öffnen.
Daneben liegen die Messwerte in `samples.json` und Bilder in Hell und Dunkel.

Der Lauf baut den Release-Stand und startet je Profil einen eigenen Dienst mit eigener Datenbank auf einem
freien Loopback-Port. Das Ziel ist immer dieser Dienst und lässt sich nicht einstellen. Es werden keine
Nachrichten verschickt und keine öffentlichen Listen geladen. Weicht ein Ergebnis ab, bricht der Test ab.

## Ergebnis je Bot-Klasse

Vollständige Anmeldungen über HTTP: Aufgabe holen, rechnen, einlösen, prüfen lassen. Die Rate ist aktiv, die
Mindestzeit beträgt 1,5 Sekunden. **Standard** sind die eingebauten Werte: 16 Bit, Listen und Automatisierung
werden nur gezählt (`count`). **Strenger** beginnt bei 17 Bit und erschwert bei Treffern um 2 Bit (`raise`).
Die CPU-Zeit ist die Rechenzeit des Bots je durchgekommener Anmeldung.

| Bot-Klasse | Standard | Strenger | Grund der Ablehnung |
| --- | --- | --- | --- |
| Einfacher HTTP-Bot ohne JavaScript | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `bad_signature` |
| Eigenes Programm ohne Browser | durchgekommen, 20 von 20, 10,9 ms | durchgekommen, 20 von 20, 39,9 ms | |
| Eigenes Programm, sendet sofort | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `too_early` |
| Eine Prüfung 20-mal verwendet | 1 von 20 | 1 von 20 | `used` |
| Prüfung aus einem anderen Formular | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `wrong_action` |
| Prüfung von einer anderen Website | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `bad_secret` |
| Massenversand von einer Adresse | gebremst, 127 von 200, 42,7 ms | gebremst, 127 von 200, 94,4 ms | `rate_limited` |
| Verteilt über 200 Adressen | durchgekommen, 200 von 200, 14,5 ms | durchgekommen, 200 von 200, 26,9 ms | |
| Verteilt über Tor-Adressen | durchgekommen, 40 von 40, 14,8 ms | gebremst, 40 von 40, 110,3 ms | |
| Verteilt über Rechenzentren | durchgekommen, 40 von 40, 14,8 ms | gebremst, 40 von 40, 113,6 ms | |
| Verteilt über Spamhaus-DROP-Adressen | durchgekommen, 40 von 40, 11,4 ms | gebremst, 40 von 40, 100,6 ms | |
| Bot mit Pausen wie ein Mensch | durchgekommen, 12 von 12, 18,9 ms | durchgekommen, 12 von 12, 28,3 ms | |

**Mischverkehr mit simulierten Besuchern**, während eine Adresse massenhaft Aufgaben abruft:

| Besucher | Standard | Strenger |
| --- | --- | --- |
| Am eigenen Anschluss | angenommen, 30 von 30 | angenommen, 30 von 30 |
| Am Anschluss des Massenversenders | **zu Unrecht abgewiesen, 0 von 10** (`rate_limited`) | **zu Unrecht abgewiesen, 0 von 10** (`rate_limited`) |

Quelle: [`crates/service/tests/bot_classes.rs`](../../crates/service/tests/bot_classes.rs). Die Adressen stehen nur
im Kopf `X-Forwarded-For` eines lokalen Proxys, die Listeneinträge sind erfunden. Die Dauer einer Aufgabe schwankt
stark, deshalb unterscheiden sich Zeilen mit gleicher Bitzahl.

## Chromium auf der Testseite

Drei Anmeldungen je Fall und Profil, macOS auf ARM64, Chromium mit Playwright 1.65.1. Alle 18 kamen durch.
Angegeben ist der Median aus CPU-Zeit und Zeit bis zur Versandbereitschaft.

| Chromium ohne Fenster | Standard | Strenger |
| --- | ---: | ---: |
| Direkt ausgefüllt | 16 Bit, 150 / 1.577 ms | 19 Bit, 495 / 1.575 ms |
| Getippt mit 85 ms je Taste | 16 Bit, 408 / 1.595 ms | 19 Bit, 1.041 / 1.573 ms |
| Getarnt, getippt | 16 Bit, 596 / 1.574 ms | **17 Bit**, 482 / 1.574 ms |

Das getarnte Chromium verbirgt `navigator.webdriver` und umgeht damit den Zuschlag für Automatisierung.
Weitere Tarnung ist dafür nicht nötig, weil Torwache kein anderes Browsermerkmal auswertet.
Die CPU-Zeit summiert alle Prozesse von Chromium einschließlich Seitenaufbau.
Quelle: [`browser/signup.spec.mjs`](../../browser/signup.spec.mjs).

Die CPU-Zeit einzelner Entscheidungen im Dienst steht in `report.html` und in den [Einzelwerten](samples.json).
Im Median lag sie bei allen Fällen unter 0,3 ms.

## Schwächen und Empfehlungen

1. **Rechnen allein hält ein eigenes Programm nicht auf.** 10.000 Anmeldungen kosten bei rund 15 ms etwa
   zweieinhalb Minuten CPU-Zeit. Formulare brauchen zusätzlich eine Prüfung des Inhalts oder eine Bestätigung per E-Mail.
   Mehr Bits treffen vor allem Besucher mit schwachen Geräten: Der Browser braucht für dieselbe Aufgabe ein Vielfaches.
2. **Verteilter Versand fällt nicht auf.** 200 Adressen mit je einer Anmeldung bleiben unter jeder Grenze.
   Empfehlung: ungewöhnlich viele Aufgaben je Einbindung über alle Adressen erkennen, zunächst nur zählen und melden.
3. **Wer am Anschluss eines Massenversenders sitzt, wird bis zu fünf Minuten ausgesperrt.** Das betrifft etwa Firmen
   und Mobilfunknetze. Empfehlung: ab der Grenze stärker erschweren statt sofort ablehnen und den Besuchern
   die Wartezeit nennen.
4. **Der Hinweis auf Automatisierung ist freiwillig.** Ein Startparameter oder ein eigenes Programm umgeht ihn.
   Er taugt für die Statistik, nicht als Schutz. Das sollte in der Beschreibung der Einstellung stehen.
5. **Listentreffer werden im Standard nur gezählt.** Mit `raise` steigt der Aufwand etwa auf das Siebenfache, alle
   Anmeldungen kommen trotzdem durch. Empfehlung: im Pilotbetrieb Trefferzahlen sammeln, dann je Liste entscheiden.
6. **Eine Adresse schafft dauerhaft 127 Anmeldungen je fünf Minuten**, hochgerechnet rund 36.000 am Tag.
   Empfehlung: ein zweites, längeres Zeitfenster prüfen.

## Grenzen

- Besucher sind simuliert. Wie oft echte Menschen abgewiesen werden, zeigt erst der Pilotbetrieb.
- Die Rechenzeiten stammen von einem Mac mit Apple-Chip. Schwache Geräte und Grafikkarten sind nicht gemessen.
- Spezialisierte Tarnwerkzeuge und das Lösen durch bezahlte Menschen sind nicht gemessen.
