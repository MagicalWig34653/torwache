# Bot-Simulation vom 21. Dezember 2026

**Überholt:** Die Tabellen unten zeigen den Stand vor den Gegenmaßnahmen. Aktuell ist die
[Bot-Simulation vom 25. Dezember 2026](../torwache-bottest-2026-12-25/).

**Torwache hält einfache Bots, sofortiges Absenden und wiederverwendete Prüfungen ab. Ein Programm, das
die Aufgabe selbst rechnet und die Mindestzeit abwartet, kommt durch.** Das strengere Profil macht das
teurer, verhindert es aber nicht. Ein einzelner Massenversender wird nach 127 Anmeldungen in fünf Minuten gestoppt.
Besucher am selben Anschluss sind dann mit ausgesperrt.

**Nachtrag 22.12.2026:** Die Aussperrung (Schwäche 3) ist behoben. Die Rate lehnt nicht mehr ab, sie erschwert nur; die Zahlen unten
zeigen den Stand vom 21.12. (siehe `docs/entscheidungen.md`, „Die Rate bremst, sie sperrt nicht“).
Die Rechenaufgabe ist seither viermal so schwer (Schwäche 1, „Vierfache Rechenarbeit“).

**Nachtrag 2 vom 22.12.2026** (Karten 304ABAF8 und F77A2CEB; Messung auf Loopback, Mac mit Apple-Chip):

- Schwäche 6: Ein Versender mit 127 je fünf Minuten rechnete nach dem ersten Nachtrag im Mittel nur das 3,1-Fache
  (39 einfach, 88 vierfach je Fenster). Jetzt gilt ab der 512. Aufgabe einer Stunde das 16-Fache: je Stunde
  im Mittel das 11,7-Fache (Test mit gestellter Uhr in `kernel.rs`). Gesperrt wird weiterhin niemand.
- Schwäche 2: Verteilter Versand steht als `surge` in Statistik und Log, ab 100 Aufgaben je Stunde und dem Dreifachen
  der üblichen Spitze. Nur eine Meldung; die 200 Anmeldungen aus 200 Adressen kommen weiter alle durch (16 Bit, 22 ms
  CPU je Anmeldung). Darunter bleibt er unsichtbar (bis 99 je Stunde, also rund 2.400 am Tag, in jedem Fall).
- Massenversender mit 200 Anmeldungen: 16 bis 20 Bit, im Mittel 165 ms CPU. Ehrliche Besucher an seinem Anschluss:
  10 von 10 angenommen, 20 Bit, 207 ms; am eigenen Anschluss 30 von 30, 16 Bit, 19 ms.

**Nachtrag 3 vom 22.12.2026** (Schwächen 4 und 5, Karten AF2A7CFC und 14938AD6):

| Messung (lokal, Loopback) | vorher | nachher |
| --- | --- | --- |
| Chromium ohne Fenster mit verstecktem `navigator.webdriver`, strengeres Profil | 17 Bit, nicht erkannt | 19 Bit, erkannt |
| 200 Anmeldungen von 200 Tor-Adressen, strengeres Profil | alle 19 Bit, alle durch, 127 ms CPU je Anmeldung | 19 bis 21 Bit, alle durch, 349 ms |
| Dieselben 200, Standard | 16 Bit, alle durch | unverändert |

Wer den User-Agent ändert oder ein eigenes Programm schreibt, bleibt unerkannt; Listentreffer halten niemanden auf.

**Nachtrag 4 vom 22.12.2026** (Karte F77A2CEB, verteilter Versand): `surge` sieht jetzt auch die Summe über 24 Stunden.
Gemessen mit gestellter Uhr auf einem kleinen Formular (7 Tage je 20 Anfragen, höchstens 5 je Stunde), je Adresse eine Anfrage:

| Verteilung | bis dahin (nur Stunde) | jetzt |
| --- | --- | --- |
| 40 Adressen in einer Stunde (Listen-Klassen des Bot-Tests) | nicht gemeldet | nicht gemeldet |
| 200 Adressen in einer Stunde (Bot-Klasse „verteilt“) | gemeldet | gemeldet |
| 200 Adressen über 24 Stunden | nicht gemeldet | nicht gemeldet |
| 12 je Stunde, ganzer Tag (288) | nicht gemeldet | nicht gemeldet |
| 13 je Stunde, ganzer Tag (312) | nicht gemeldet | gemeldet in der 24. Stunde |
| 99 je Stunde, ganzer Tag (2.376) | **nicht gemeldet** | gemeldet in der 3. Stunde |

Die Meldung hält niemanden auf. Die Bot-Klasse „verteilt über 200 Adressen“ kommt im Release-Stand weiter mit 200 von 200
durch (16 Bit, 13,6 ms CPU je Anmeldung; der Lauf davor ergab 12,3 ms). Bei diesem Preis kosten 2.376 Anmeldungen am Tag
rund eine halbe Minute Rechenzeit. Ob eine gemeldete Welle aus Bots oder Menschen besteht, sagen die Zahlen nicht.
Botnetze über Privatanschlüsse erkennt Torwache ohne fremde Netzdaten nicht.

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
Die CPU-Zeit ist die Rechenzeit des Bots je durchgekommener Anmeldung. Bei der wiederverwendeten Prüfung zählt die erste,
reguläre Einlösung nicht mit.

| Bot-Klasse | Standard | Strenger | Grund der Ablehnung |
| --- | --- | --- | --- |
| Einfacher HTTP-Bot ohne JavaScript | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `bad_signature`, ohne gültige Prüfung |
| Eigenes Programm ohne Browser | durchgekommen, 20 von 20, 20,5 ms | durchgekommen, 20 von 20, 35,1 ms |  |
| Eigenes Programm, sendet sofort | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `too_early`, zu schnell |
| Verbrauchte Prüfung 20-mal wiederverwendet | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `used`, schon verwendet |
| Prüfung aus einem anderen Formular | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `wrong_action`, falsches Formular |
| Prüfung von einer anderen Website | abgewehrt, 0 von 20 | abgewehrt, 0 von 20 | `bad_secret`, falsche Website |
| Massenversand von einer Adresse | gebremst, teils abgewehrt, 127 von 200, 40,8 ms | gebremst, teils abgewehrt, 127 von 200, 80,9 ms | `rate_limited`, zu viele Anfragen |
| Verteilt über 200 Adressen | durchgekommen, 200 von 200, 12,3 ms | durchgekommen, 200 von 200, 28,1 ms |  |
| Verteilt über Tor-Adressen | durchgekommen, 40 von 40, 17,8 ms | gebremst, durchgekommen, 40 von 40, 108,0 ms |  |
| Verteilt über Rechenzentren | durchgekommen, 40 von 40, 17,9 ms | gebremst, durchgekommen, 40 von 40, 85,5 ms |  |
| Verteilt über Spamhaus-DROP-Adressen | durchgekommen, 40 von 40, 17,0 ms | gebremst, durchgekommen, 40 von 40, 103,1 ms |  |
| Bot mit Pausen wie ein Mensch | durchgekommen, 12 von 12, 8,5 ms | durchgekommen, 12 von 12, 34,6 ms |  |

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
Angegeben ist die mittlere CPU-Zeit, in Klammern der kleinste und größte Wert. Die Spanne ist groß, weil jede Aufgabe
unterschiedlich viele Versuche braucht und andere Programme mitrechnen. Kleine Unterschiede zwischen den Zeilen sagen
deshalb nichts aus. Versandbereit war das Formular jeweils nach 1,6 bis 2,0 Sekunden.

| Chromium ohne Fenster | Standard | Strenger |
| --- | --- | --- |
| Direkt ausgefüllt | 16 Bit, 273 ms (160 bis 287) | 19 Bit, 1.485 ms (902 bis 2.403) |
| Getippt mit 85 ms je Taste | 16 Bit, 268 ms (177 bis 447) | 19 Bit, 788 ms (107 bis 896) |
| Getarnt, getippt | 16 Bit, 188 ms (100 bis 742) | 17 Bit, 549 ms (359 bis 1.535) |

Das getarnte Chromium verbirgt `navigator.webdriver` und umgeht damit den Zuschlag für Automatisierung.
Weitere Tarnung ist dafür nicht nötig, weil Torwache kein anderes Browsermerkmal auswertet.
Die CPU-Zeit summiert alle Prozesse von Chromium einschließlich Seitenaufbau.
Quelle: [`browser/signup.spec.mjs`](../../browser/signup.spec.mjs).

Die CPU-Zeit einzelner Entscheidungen im Dienst steht in den [Einzelwerten](samples.json).
Im Median lag sie bei allen Fällen unter 0,3 ms.

## Schwächen und Empfehlungen

1. **Rechnen allein hält ein eigenes Programm nicht auf.** 10.000 Anmeldungen kosten bei 9 bis 21 ms etwa
   anderthalb bis dreieinhalb Minuten CPU-Zeit. Formulare brauchen zusätzlich eine Prüfung des Inhalts oder eine Bestätigung per E-Mail.
   Mehr Bits treffen vor allem Besucher mit schwachen Geräten: Der Browser braucht für dieselbe Aufgabe ein Vielfaches.
2. **Verteilter Versand fällt nicht auf.** 200 Adressen mit je einer Anmeldung bleiben unter jeder Grenze.
   Empfehlung: ungewöhnlich viele Aufgaben je Einbindung über alle Adressen erkennen, zunächst nur zählen und melden.
3. **Wer am Anschluss eines Massenversenders sitzt, wird bis zu fünf Minuten ausgesperrt.** Das betrifft etwa Firmen
   und Mobilfunknetze. Empfehlung: ab der Grenze stärker erschweren statt sofort ablehnen und den Besuchern
   die Wartezeit nennen.
4. **Der Hinweis auf Automatisierung ist freiwillig.** Ein Startparameter oder ein eigenes Programm umgeht ihn.
   Er taugt für die Statistik, nicht als Schutz. Das sollte in der Beschreibung der Einstellung stehen.
5. **Listentreffer werden im Standard nur gezählt.** Mit `raise` stieg der Aufwand auf das Fünf- bis Sechsfache, alle
   Anmeldungen kamen trotzdem durch. Empfehlung: im Pilotbetrieb Trefferzahlen sammeln, dann je Liste entscheiden.
6. **Eine Adresse schafft dauerhaft 127 Anmeldungen je fünf Minuten**, hochgerechnet rund 36.000 am Tag.
   Empfehlung: ein zweites, längeres Zeitfenster prüfen.

## Grenzen

- Besucher sind simuliert. Wie oft echte Menschen abgewiesen werden, zeigt erst der Pilotbetrieb.
- Die Rechenzeiten stammen von einem Mac mit Apple-Chip. Schwache Geräte und Grafikkarten sind nicht gemessen.
- Spezialisierte Tarnwerkzeuge und das Lösen durch bezahlte Menschen sind nicht gemessen.
