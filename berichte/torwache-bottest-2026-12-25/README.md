# Bot-Simulation vom 25. Dezember 2026

**Torwache hält einfache Bots, sofortiges Absenden und wiederverwendete Prüfungen vollständig ab. Wer die Aufgabe
rechnet und kurz wartet, kommt durch, mit oder ohne Browser.** Massenversand von einer Adresse wird teurer, aber nicht
gestoppt. Ein wichtiges Formular braucht deshalb zusätzlich eine Prüfung des Inhalts oder eine Bestätigung per E-Mail.

Dieser Bericht ersetzt die Tabellen der [Bot-Simulation vom 21. Dezember](../torwache-bottest-2026-12-21/). Seitdem ist
die Rechenaufgabe viermal so schwer, und Besucher am Anschluss eines Massenversenders werden nicht mehr abgewiesen.

## Wie weit kommt welcher Bot?

Durchgekommen heißt: Das Formular hätte die Anmeldung angenommen. Die Rechenzeit gilt je durchgekommener Anmeldung.
**Standard** sind die eingebauten Werte. **Strenger** erschwert die Aufgabe zusätzlich bei Adressen aus den IP-Listen
und bei erkannter Automatisierung.

| Bot-Klasse | Standard | Strenger | Warum abgewiesen |
| --- | --- | --- | --- |
| Einfacher Bot ohne JavaScript | **0 %** (0 von 20) | **0 %** (0 von 20) | keine gültige Prüfung |
| Eigenes Programm, sendet sofort | **0 %** (0 von 20) | **0 %** (0 von 20) | zu schnell |
| Verbrauchte Prüfung wiederverwendet | **0 %** (0 von 20) | **0 %** (0 von 20) | schon verwendet |
| Prüfung aus einem anderen Formular | **0 %** (0 von 20) | **0 %** (0 von 20) | falsches Formular |
| Prüfung von einer anderen Website | **0 %** (0 von 20) | **0 %** (0 von 20) | falsche Website |
| Eigenes Programm, rechnet und wartet | 100 % (20 von 20), 65 ms | 100 % (20 von 20), 123 ms | |
| Bot mit Pausen wie ein Mensch | 100 % (12 von 12), 91 ms | 100 % (12 von 12), 139 ms | |
| Massenversand von einer Adresse | 100 % (200 von 200), gebremst, 532 ms | 100 % (200 von 200), gebremst, 568 ms | |
| Verteilt über 200 Adressen | 100 % (200 von 200), 92 ms | 100 % (200 von 200), 80 ms | |
| Verteilt über 40 Tor-Adressen | 100 % (40 von 40), 89 ms | 100 % (40 von 40), gebremst, 312 ms | |
| Verteilt über 40 Rechenzentrums-Adressen | 100 % (40 von 40), 70 ms | 100 % (40 von 40), gebremst, 347 ms | |
| Verteilt über 40 Adressen der Sperrliste Spamhaus DROP | 100 % (40 von 40), 98 ms | 100 % (40 von 40), gebremst, 224 ms | |
| Flut über 200 Tor-Adressen | 100 % (200 von 200), 84 ms | 100 % (200 von 200), gebremst, 826 ms | |
| Chromium ohne Fenster, direkt ausgefüllt | 100 % (3 von 3), 470 ms | 100 % (3 von 3), gebremst, 340 ms | |
| Chromium ohne Fenster, getippte Eingabe | 100 % (3 von 3), 280 ms | 100 % (3 von 3), gebremst, 770 ms | |
| Chromium ohne Fenster, teilweise getarnt | 100 % (3 von 3), 270 ms | 100 % (3 von 3), gebremst, 340 ms | |
| Chromium, vollständig getarnt | nicht gemessen | nicht gemessen, würde nicht erkannt und nicht gebremst | |

**Teilweise getarnt** heißt: Der Browser verbarg das Merkmal für Automatisierung (`navigator.webdriver`), nannte sich aber
weiter „HeadlessChrome“. Nur an diesem Namen wurde er im strengeren Profil erkannt und gebremst. Wer auch den Namen
ändert oder ein sichtbares Fenster nutzt und das Merkmal verbirgt, wird nicht erkannt und kommt so leicht durch wie im Standard.

Die Rechenzeit schwankt stark, weil jede Aufgabe unterschiedlich viele Versuche braucht. Verlässlich ist die Schwierigkeit:
18 Bit als Grundwert, 20 Bit (vierfache Arbeit) bei einem Treffer im strengeren Profil, bis 22 Bit (sechzehnfache Arbeit)
bei großer Menge. Bei Chromium steht der mittlere von nur drei Werten, einschließlich Seitenaufbau; dort sind
Unterschiede zwischen den Zeilen Zufall. Alle Einzelwerte: [samples.json](samples.json).

**Simulierte echte Besucher**, während eine Adresse massenhaft Aufgaben abruft:

| Besucher | Standard | Strenger |
| --- | --- | --- |
| Am eigenen Anschluss | alle angenommen, 30 von 30 | alle angenommen, 30 von 30 |
| Am Anschluss des Massenversenders | alle angenommen, 10 von 10, sechzehnfache Arbeit | alle angenommen, 10 von 10, sechzehnfache Arbeit |

## Was hilft wogegen?

| Bot-Klasse | Schutz heute | Empfehlung |
| --- | --- | --- |
| Ohne JavaScript, sofort gesendet, wiederverwendet, weitergegeben | reicht aus | Das Formular muss die Prüfung auf dem Server einlösen und Website und Formular vergleichen (README, „Formular prüfen und testen“). |
| Eigenes Programm, auch mit Pausen | kostet nur Rechenzeit | Inhalt prüfen (Links, Wiederholungen), verstecktes Köderfeld im Formular, Newsletter erst nach Bestätigung per E-Mail. |
| Massenversand von einer Adresse | bis zu sechzehnfache Arbeit | Zusätzlich im Formular die Zahl der Nachrichten je Empfänger oder E-Mail-Adresse begrenzen. |
| Verteilt über viele Adressen | Hinweis `surge` in Statistik und Log, keine Bremse | Den Hinweis beobachten. Bei einer Welle vorübergehend eine Bestätigung per E-Mail verlangen oder die Grundschwierigkeit erhöhen. |
| Tor, Rechenzentren, Sperrliste | wird im Standard nur gezählt | Erst die Trefferzahlen ansehen, dann je Liste auf `raise` stellen. Das bremst, sperrt aber niemanden. |
| Chromium ohne Fenster, auch teilweise getarnt | wird im Standard nur gezählt | `automation` auf `raise` stellen. Das bremst nur Browser, die sich selbst verraten. |
| Chromium, vollständig getarnt | wird nicht erkannt, kostet nur Rechenzeit | Wie beim eigenen Programm: Inhalt prüfen, verstecktes Köderfeld, Bestätigung per E-Mail. |

Die Grundschwierigkeit weiter zu erhöhen trifft vor allem Besucher mit schwachen Geräten: 10.000 verteilte Anmeldungen
kosten einen Bot auch jetzt nur rund eine Viertelstunde Rechenzeit.

## Aufbau

- Ziel war ausschließlich ein eigener Dienst, den der Test selbst startet und der nur auf demselben Rechner erreichbar
  ist, dazu eine eigene Testseite. Kein Live-System, keine fremde Seite, kein Lasttest gegen einen Server.
- Release-Stand mit den eingebauten Standardwerten, Bremse je Adresse eingeschaltet, 1,5 Sekunden Mindestzeit.
- Besucheradressen und Listeneinträge sind erfunden und stehen nur im Kopf der lokalen Anfragen.
- Gemessen unter Linux auf einem Testrechner von GitHub (AMD EPYC 9V74). Rechenzeiten sind deshalb nicht mit dem Bericht vom
  21. Dezember vergleichbar, der auf einem Mac entstand. Die Durchkommensquoten hängen nicht vom Rechner ab.

Selbst ausführen (macOS oder Linux, Rust stable, Node 24, einige Minuten):

```sh
cd frontend && npm ci && npm run build
cd ../browser && npm ci && npx playwright install chromium
npm run check:local
```

Danach `browser/local-results/report.html` öffnen. Weicht eine Klasse vom erwarteten Ergebnis ab, bricht der Lauf ab.
Quellen: [`bot_classes.rs`](../../crates/service/tests/bot_classes.rs) und [`signup.spec.mjs`](../../browser/signup.spec.mjs).

## Grenzen

- Echte Menschen wurden nicht gemessen. Wie oft sie abgewiesen werden, zeigt erst der Betrieb.
- Vollständig getarnte Browser, schwache Geräte, Grafikkarten und das Lösen durch bezahlte Menschen sind nicht gemessen.
- Botnetze über Privatanschlüsse erkennt Torwache ohne fremde Netzdaten nicht.
