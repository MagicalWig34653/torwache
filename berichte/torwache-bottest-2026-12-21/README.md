# Lokaler Prüfbericht vom 21. Dezember 2026

**Alle zwölf regulären Chromium-Anmeldungen kamen durch.** Die Testseite wies alle sechs
Anfragen ohne Widget-Antwort mit HTTP 412 ab. Die strengere Einstellung erhöhte den
Rechenaufwand. Eine Anmeldung war erst nach 5,7 Sekunden versandbereit. Für eine
Verschärfung der Standardwerte ist diese Stichprobe zu klein.

## Selbst ausführen

Auf macOS oder Linux mit Rust stable, Node 24 und npm im Repository starten.
Die Installation der Abhängigkeiten kann Internetzugang benötigen.

```sh
cd browser
npm ci
npx playwright install chromium
npm run check:local
```

Der letzte Befehl baut den Release-Stand, prüft die lokalen Regeln und startet pro Profil
einen eigenen Dienst mit eigener SQLite-Datenbank sowie die Testseite auf freien
Loopback-Ports. Er beendet die Prozesse und entfernt die Testdatenbanken. Es werden
keine Nachrichten verschickt und keine öffentlichen Listen geladen. Der Lauf hat kein
konfigurierbares Ziel. Beim nächsten Lauf ersetzt Playwright den Inhalt von `browser/local-results/`.

Öffnen Sie anschließend **`browser/local-results/report.html`** im Browser.
Daneben liegen die Messwerte in `samples.json` und Bilder in Hell und Dunkel.
Bei einer unerwarteten Antwort bricht der Test mit der betreffenden Prüfung ab.
Nur ein vollständig bestandener Lauf eignet sich für den Vergleich.

## Testseite mit lokalem Release-Dienst

Drei Beobachtungen je Eingabeart und Profil, macOS auf ARM64, Chromium 159 mit
Playwright 1.65.1 bei 390 × 844 CSS-Pixeln. Das [Formular](../../browser/newsletter.html)
verwendet das eingebettete Widget und die Aktion `signup`. Die Rate ist aktiv und die
Mindestzeit beträgt 1,5 Sekunden. Das Standardprofil zählt Automatisierung bei 16 Bit.
Das strengere Profil beginnt bei 17 Bit und erhöht bei diesem Browser auf 19 Bit.

| Eingabe | Standard · CPU / bis bereit | Strenger · CPU / bis bereit | Ergebnis |
| --- | ---: | ---: | --- |
| Direkt ausgefüllt | 303 / 1.573 ms | 1.616 / 1.572 ms | 3 von 3 je Profil angenommen |
| Getippt mit 85 ms je Taste | 171 / 1.572 ms | 2.272 / 1.906 ms | 3 von 3 je Profil angenommen |
| HTTP ohne JavaScript und Token | kein Browser | kein Browser | 3 von 3 je Profil abgewehrt, HTTP 412 |

Die Tabelle zeigt jeweils den Median. Der [Browsertest](../../browser/signup.spec.mjs)
misst ab Navigation bis zur ausgefüllten E-Mail-Adresse und vorliegenden Widget-Antwort.
Die CPU-Zeit summiert die Prozesszeiten von Chromium einschließlich Seitenaufbau.
Für zwischenzeitlich entstandene Prozesse zählt die Zeit seit Start, beendete Prozesse fehlen.
Parallele Arbeit kann mehr CPU-Zeit verbrauchen als Zeit an der Uhr vergeht.
Erst danach sendet der Test das Formular und prüft die Bestätigung. Wartezeit und
Rechenaufwand schwanken bei jeder Aufgabe. Die [Einzelwerte](samples.json) enthalten
weder Tokens noch Schlüssel.

## Entscheidungen im lokalen Release-Prozess

Der [Diensttest](../../crates/service/tests/policy_report.rs) verwendet dieselbe
Dienstimplementierung mit SQLite und kontrollierter Uhr. Er prüft jeden Fall dreimal
je Profil. Angegeben ist die mittlere der drei CPU-Zeiten des prüfenden Threads in
Millisekunden. Sie umfasst nur den jeweiligen Aufruf im Dienst. Die Vorbereitung
der Testdaten, die Berechnung einer gültigen Antwort und Netzwerkzeit sind ausgenommen.
Werte unter 0,001 ms liegen nahe an der Auflösung der Messung.

| Prüfung | Standard | Strenger | Ergebnis |
| --- | ---: | ---: | --- |
| Fehlendes Token | < 0,001 | < 0,001 | abgewehrt, `bad_signature` im Kern |
| Gültiges Token nach abgelehnten Prüfungen | 0,047 | 0,072 | durchgekommen, genau einmal |
| Andere Formularaktion | 0,002 | 0,003 | abgewehrt, `wrong_action` |
| Secret einer anderen Einbindung | 0,001 | 0,002 | abgewehrt, `bad_secret` |
| Erneute Verwendung | 0,010 | 0,007 | abgewehrt, `used` |
| 1 ms vor dem Mindestalter | 0,003 | 0,002 | abgewehrt, `too_early` |
| Rate, 40. Aufgabe | 0,002 | 0,002 | erschwert auf 18 bzw. 19 Bit |
| Rate, 128. Aufgabe | < 0,001 | < 0,001 | abgewehrt, `rate_limited` |
| Tor | 0,002 | 0,002 | gezählt bei 16 Bit bzw. erschwert auf 19 Bit |
| Rechenzentrum | 0,002 | 0,003 | gezählt bei 16 Bit bzw. erschwert auf 19 Bit |
| Spamhaus DROP | 0,002 | 0,002 | gezählt bei 16 Bit bzw. erschwert auf 19 Bit |

Die Kontrollfälle prüfen die Bindung an Aktion und Secret sowie den einmaligen Verbrauch.
Für das Mindestalter liegt eine feste Testeingabe vor. Der Dienst entscheidet über das
Alter vor der Rechenprüfung. Die Rate wird durch lokale Aufrufe im Speicher geprüft.
Die drei Listen werden mit synthetischen Testdaten gefüllt. Der Test prüft die Zähler
und die ausgegebene Schwierigkeit in `count` und `raise`. „Gebremst“ im HTML-Bericht
bezeichnet eine schwerere Aufgabe. Bei Rate und Listen wird keine vollständige
Anmeldung gemessen.

## Grenzen

- Kein Stealth-Browser und kein eigenständiger nativer Bot. Der Rust-Test verwendet
  die vorhandene Testhilfe zur Vorbereitung gültiger Tokens.
- Kein Massenversand, kein verteilter Netzwerkverkehr und kein Wechsel zwischen echten Websites.
- Die Tastatureingabe ist automatisiert. Für Mischverkehr mit echten Menschen liegt keine
  Messung vor. Separat prüft der [Fehlalarmtest](../../crates/service/tests/false_positive.rs)
  160 reguläre Vorgänge mit Standardwerten und simulierten Besuchern. Alle wurden angenommen.

## Befunde und Empfehlungen

1. **Eine erfolgreiche Prüfung belegt keine menschliche Eingabe.** Beide Profile nahmen
   alle regulären Browseranmeldungen an, auch mit automatisierter Eingabe. Für die
   Bewertung des Schutzes bestätigte Anmeldungen separat von gelösten Aufgaben zählen.
2. **Lange Wartezeiten können im Median untergehen.** Bei direkter Eingabe lagen im
   strengeren Profil zwei Werte bei 1.572 ms, einer bei 5.673 ms. Vor einer Änderung
   auf schwächeren Geräten auch die langsamsten Vorgänge und Abbrüche erfassen.
3. **Die Fehlalarmquote für geteilte Anschlüsse bleibt unbekannt.** Die Prüfung der
   Rate belegt das Verhalten an den Grenzen. Wie viele echte Besucher diese Grenzen
   erreichen, lässt sich daraus nicht ableiten. Im Pilotbetrieb die Ablehnungsgründe
   und erfolgreiche Wiederholungen zusammen auswerten.
