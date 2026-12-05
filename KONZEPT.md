# torwache: Konzept für einen eigenen Turnstile-Ersatz in Rust

Stand 05.12.2026, Fassung 4. **Nur Konzept**: nichts gebaut, nichts getestet. Alle Zahlen zum neuen Dienst sind Vorschläge, keine Messwerte.

Öffentliches Repository: <https://github.com/MagicalWig34653/torwache>

**Neu gegenüber Fassung 3:** serifenlose Schrift; eigenes öffentliches Projekt `torwache` (Kundenbezogenes steht nicht darin); neuer
Abschnitt 5 zu offenen IP-Listen, dazu die offene Entscheidung 4 in Abschnitt 13.

## Kurzfassung

- Eigenes Projekt, ein Rust-Dienst im Container, dazu ein kleines JavaScript-Widget ohne Framework. Kein fremder Code.
- Ehrliches Ziel: einfache Bots und Massenversand teuer und auffällig machen. Ein gut gebauter KI-Agent in einem echten Browser kommt durch.
- Version 1 blockiert nur nach **nachprüfbaren** Regeln (Signatur, Rechenaufgabe, Alter, Einmaligkeit, Rate; dazu ein **Mindestalter**: zwischen Ausgabe der Aufgabe und Lösung müssen etwa 1,5 s liegen). Kein Verhaltens-Score, der echte Menschen aussperren kann.
- Offene IP-Listen (Tor, Rechenzentren, Spamhaus DROP) ersetzen nur einen kleinen Teil von Cloudflares IP-Wissen. Sie werden zuerst nur gezählt und sperren nie (Abschnitt 5).
- Eigene API unter `/v1/`; dazu eine schmale Turnstile-Umstiegsschicht.
- Neustart und Ablauf führen zu keiner Ablehnung durch alte Tokens; beim Update bleibt eine kurze Ausfalllücke (Abschnitt 6).
- Offene Entscheidungen: Abschnitt 13.

## 1. Bedrohungsmodell

| Angreifer | Ziel in Version 1 | Womit |
|---|---|---|
| Skript, das das Formular ohne Browser abschickt | abwehren | ohne gültiges Token keine Annahme |
| Einfacher Formular-Spambot, Headless-Browser von der Stange | meist abwehren | Rechenaufgabe, Mindestalter, Rate, Automationsmerker |
| Wiederholen eines abgefangenen Tokens | abwehren | Einmaligkeit, kurze Gültigkeit, Bindung an Website und Aktion |
| Massenversand von einer IP | bremsen | Rate je IP, steigende Schwierigkeit, Sperren im Formular-Server |
| Gezielter Angreifer, der unseren Quelltext liest und die Aufgabe nativ löst | nur bremsen | die Rate; die Rechenaufgabe kostet ihn fast nichts |
| KI-Agent in einem echten Browser, Klickfarm, verteiltes Botnetz mit Privat-IPs | **nicht erreichbar** | siehe unten |

**Ohne Cloudflare nicht erreichbar:** netzweite Reputation einer IP oder eines Geräts über Millionen Websites, laufend nachgepflegte Erkennung
von Automationswerkzeugen, TLS-/HTTP-Fingerabdrücke im großen Vergleich. Wir sehen nur unsere eigenen wenigen Anfragen. Der Ersatz ist also
in der Bot-Erkennung **schwächer** als Turnstile; der Gewinn ist: kein Drittanbieter, keine Datenübermittlung nach außen, Betrieb und
Verhalten in eigener Hand.

Weitere Risiken: Überlastung des Dienstes selbst (billige Aufgaben-Ausgabe, harte Obergrenzen), Diebstahl des Signaturschlüssels
(Docker-Secret, Rotation), gefälschte Besucher-IP (Proxy-Header nur von eingetragenen Proxys).

## 2. Architektur

Ein Cargo-Workspace:

- `pruefung` (Bibliothek): Aufgabe erzeugen und signieren, Lösung prüfen, Token ausstellen und prüfen, Verbrauchsliste. Ohne Netzwerk, mit festen Testvektoren.
- `dienst` (Binary, HTTP): API, Raten, Konfiguration, Auslieferung des Widgets.
- `widget/`: eine JavaScript-Datei plus Web Worker, ohne Framework und Build-Kette. Das Widget ist zwangsläufig JavaScript; „eine Sprache“
  gilt für Server und Prüfbibliothek. Rust nach WebAssembly erst, wenn Messungen auf schwachen Handys es verlangen (es bräuchte zusätzlich
  eine gelockerte Content-Security-Policy).

**Zustand:** keine Datenbank, kein Redis, **eine** Instanz. Aufgaben und Tokens sind signiert; der Schlüssel liegt als Docker-Secret vor und
bleibt über Neustarts gleich. Nur die Liste der verbrauchten Tokens wird zusätzlich in eine kleine Datei auf einem Volume geschrieben, und
zwar **bevor** der Dienst „erfolgreich“ antwortet. Beim Start wird sie gelesen, abgelaufene Einträge fallen weg. So bleiben offene Tokens
nach einem Neustart gültig, ohne dass ein verbrauchtes wieder gilt. Fehlt die Datei oder ist sie unlesbar (auch beim ersten Start), gelten
Tokens von vor dem Start nicht. Lässt sie sich nicht schreiben, antwortet der Dienst „nicht verfügbar“ (503) statt „ungültig“. Mehrere
Instanzen sind nicht vorgesehen.

**Speichergrenzen (Vorschlag):** Verbrauchsliste höchstens 100 000 Einträge, je Eintrag bis zum Ablauf; ist sie voll, wird abgelehnt statt
Altes verdrängt. Aufgaben selbst werden nicht gespeichert (signiert, zustandslos).

## 3. Ablauf und eigene API

1. `POST /v1/challenge` mit `sitekey`, `action` → signierte Aufgabe (Zufallswert, Schwierigkeit, Ausstellzeit, Ablauf, erlaubter Host).
2. Der Web Worker sucht eine Zahl, deren SHA-256 mit der Aufgabe genügend führende Nullbits hat.
3. `POST /v1/solve` → Token (signiert, 5 Minuten, einmalig).
4. Das Formular sendet das Token mit. Der Server des Betreibers ruft `POST /v1/verify` mit `secret`, `token`, erwarteter `action` auf.
5. Antwort: `success`, `reason`, `hostname`, `action`, `issued_at`. Der Aufruf verbraucht das Token.

- Je Website ein Schlüsselpaar (öffentlicher `sitekey`, geheimes `secret`) und eine Liste erlaubter Hostnamen (geprüft am `Origin` der Aufgabe).
- `action` trennt Formulare, damit ein Token des Kontaktformulars nicht für ein anderes Formular gilt.
- Fehlergründe sind feste Kennungen (`expired`, `used`, `bad_signature`, `wrong_action`, `rate_limited`, `bad_secret`, `before_start` für den Fall ohne Verbrauchsdatei); keine Details über Signale.
- `GET /healthz`; Zähler je Ergebnis und Website, ohne IP.
- Verwaltung in Version 1 nur über Konfigurationsdatei und Secrets, keine Oberfläche.

## 4. Signale: was taugt, was ist Theater

Ideenquelle war FCaptcha (MIT, [https://github.com/WebDecoy/FCaptcha](https://github.com/WebDecoy/FCaptcha)). Es wird **kein Code übernommen**. Gelesen wurden README,
Bewertungslogik des Go-Servers (teilweise nur als Zusammenfassung), Compliance-, Barrierefreiheits- und Benchmark-Texte, nicht das Widget
selbst. Angaben über FCaptcha sind Aussagen seines Projekts, von uns nicht nachgemessen.

Grundsatz: Was der Browser über sich selbst meldet, kann ein Angreifer fälschen, erst recht, wenn Quelltext und Schwellen offen sind.

| Signal | Urteil | Begründung | In Version 1 |
|---|---|---|---|
| Signierte, ablaufende, einmalige Tokens | taugt | vom Server prüfbar, nicht fälschbar | blockiert |
| Website- und Aktionsbindung | taugt | verhindert Weiterverwenden | blockiert |
| Mindestalter (Zeit zwischen Ausgabe und Lösung, z. B. 1,5 s) | taugt begrenzt | vom Server gemessen; Warten kann jeder, begrenzt aber den Durchsatz je Sitzung | blockiert |
| Proof-of-Work (SHA-256, Start etwa 2^16 Versuche) | Bremse, kein Beweis | native Rechner sind um Größenordnungen schneller als Handys; FCaptcha selbst nennt ihn eher Zeit- als Kostenschranke | blockiert |
| Rate je IP, steigende Schwierigkeit | taugt | vom Server gesehen; Vorsicht bei geteilten IPs (Mobilfunk, Firmen-WLAN), darum erst erschweren, dann bremsen | erschwert/bremst |
| `navigator.webdriver` | billiger Hinweis | fängt nur nachlässige Automation | nur zählen |
| Spuren des Debug-Protokolls (CDP), Headless-Merkmale | brüchig | Wettrüsten mit jeder Browser-Version, ohne laufende Pflege wertlos | nein |
| Maus-, Touch-, Scroll-, Tippverhalten | überwiegend Theater für uns | selbst gemeldet; Schwellen brauchen viele echte Menschen als Vergleich; trifft Tastatur-, Screenreader- und motorisch eingeschränkte Nutzer | nein |
| Canvas-, WebGL-, Audio-, Schriften-Fingerabdruck | Theater und Datenschutzlast | identifiziert Geräte, erkennt keine Menschen | nein, auch später nicht |
| Unsichtbare Erkennung von KI-Agenten im echten Browser | nicht zuverlässig machbar | FCaptcha berichtet selbst, dass browserinterne Agenten und Menschen dieselben Werte erreichen | nein |
| Bild-KI-/„Vision-AI“-Erkennung | Theater | aus dem Browser heraus nicht belastbar feststellbar | nein |
| Selbstauskunft von Agenten (User-Agent, signierte Web-Bot-Auth) | taugt nur für ehrliche Agenten | Angreifer melden sich nicht | später, falls gebraucht |
| TLS-Fingerabdruck (JA3/JA4) | hier nicht nutzbar | TLS endet am vorgeschalteten Proxy; Angabe vom Client ist fälschbar | nein |
| Offene Listen für Tor, Rechenzentren, gekaperte Netze | begrenzt | sieht nur einen Teil; trifft auch echte Menschen (Abschnitt 5) | nur zählen |
| Honigtopf-Feld im Formular | billig, nützlich gegen Simple | gehört ins Formular bzw. in den Formular-Server, nicht in den Dienst | offen, getrennt vom Dienst |
| Gewichteter Gesamtscore mit Sperrschwelle | nicht in Version 1 | ohne Vergleichsdaten Scheingenauigkeit mit Fehlalarmen | nein |

**Keine Cookies, kein localStorage, keine Gerätekennung.** Die IP wird nur flüchtig für die Rate gehalten (höchstens eine Stunde) und nicht
geloggt. Ob Widget und IP-Verarbeitung ohne Einwilligung zulässig sind (§ 25 TDDDG, DSGVO), und die Anpassung der Datenschutzerklärung sind
vor dem Einsatz rechtlich zu prüfen.

## 5. Offene IP-Listen statt Cloudflares IP-Wissen

Cloudflare bewertet IPs aus dem Verkehr sehr vieler Websites. Offene Listen können das **nicht** nachbilden. Sie sagen nur: Diese Adresse ist
ein Tor-Ausgang, gehört zu einem Rechenzentrum oder zu einem Netz, das bekanntermaßen Kriminellen dient. Botnetze mit Privatanschlüssen und
„Residential Proxies“ bleiben unsichtbar.

### Bewertung (Quellen abgerufen am 05.12.2026)

| Quelle | Inhalt | Lizenz bzw. Bedingungen | Aktualität | Urteil |
|---|---|---|---|---|
| [Tor Project: Bulk-Exit-Liste](https://check.torproject.org/torbulkexitlist) | Tor-Ausgangsknoten (IPv4) | an der Datei selbst keine Lizenzangabe; die [Metrics-Daten](https://metrics.torproject.org/collector.html) des Projekts stehen unter CC0 | laufend neu erzeugt | **ja** |
| [Spamhaus DROP, DROPv6](https://www.spamhaus.org/drop/) | gekaperte oder an Kriminelle vergebene Netze (IPv4-Datei: 1759 Einträge) | kostenlos nach [DROP-Bedingungen](https://www.spamhaus.org/drop/terms/); bei Nutzung im Produkt Spamhaus nennen, Datum und ©-Zeile bei den Daten lassen | Zeitstempel in der Datei, vom selben Tag | **ja** |
| [X4BNet lists_vpn](https://github.com/X4BNet/lists_vpn) | Netze von Rechenzentren und VPN-Anbietern, IPv4 und IPv6 | MIT laut README (keine eigene LICENSE-Datei gefunden); je nach Bauweise gilt zusätzlich die Lizenz der ASN-Quelle | Repository am 05.12. aktualisiert | **ja**, Rechenzentrums-Liste |
| [IPtoASN](https://iptoasn.com/) | Zuordnung IP zu ASN; Rechenzentrums-ASNs müsste man selbst pflegen | Seite nennt Public Domain (PDDL 1.0); ob für Daten oder nur Quelltext, ist nicht eindeutig | stündlich | Reserve |
| [IPinfo Lite](https://ipinfo.io/lite) | IP zu ASN und Land | CC BY-SA 4.0 mit Namensnennung | täglich | Reserve (Konto bzw. Token nötig) |
| [DB-IP Lite](https://db-ip.com/db/lite.php) | IP zu ASN und Land | CC BY 4.0 mit Namensnennung | monatlich | Reserve, eher träge |
| [FireHOL-Sammellisten](https://github.com/firehol/blocklist-ipsets) | Zusammenzug vieler Listen | keine einheitliche Lizenz, jede Quelle hat eigene; `level1` enthält DShield ([CC BY-NC-SA](https://feeds.dshield.org/block.txt)) und private Adressbereiche wie `10.0.0.0/8` | Repository am 05.12. aktualisiert | **nein**; lieber Quellen direkt |
| [blocklist.de](https://www.blocklist.de/en/export.html) | Angreifer auf SSH, Mail, Web | keine Lizenz auf der Export-Seite gefunden | alle 30 Minuten | nein, solange die Lizenz unklar ist |
| [abuse.ch Feodo Tracker](https://feodotracker.abuse.ch/blocklist/) | Steuerserver von Botnetzen | CC0 laut [Nutzungsbedingungen](https://abuse.ch/terms-of-use/), Fair-Use-Regeln | alle 5 Minuten | nein: das sind keine Formular-Absender |
| [AbuseIPDB](https://www.abuseipdb.com/pricing) | gemeldete Angreifer | Weitergabe nur mit Erlaubnis; kostenlos 5 Listenabrufe je Tag mit bis zu 10 000 IPs | nach Tarif | nein: Konto, Bedingungen |
| [StopForumSpam](https://stopforumspam.com/license) | Forenspammer | abgewandelte Creative-Commons-Lizenz mit Einschränkungen (kein Weiterverkauf, keine Bearbeitung) | nicht geprüft | später prüfen, falls Formularspam bleibt |

Nicht bewertet: MaxMind GeoLite2 (Konto und eigene Lizenz) und CrowdSec (Liste an Teilnahme gebunden). Das ist eine technische Einschätzung,
keine Rechtsberatung.

### Auswahl für Version 1

1. Tor-Ausgänge (Tor Project).
2. Spamhaus DROP und DROPv6.
3. Rechenzentren (X4BNet `output/datacenter`).

### Einbindung

- Der Dienst lädt die Dateien selbst über feste HTTPS-Adressen aus der Betreiberkonfiguration: Tor stündlich, die anderen einmal am Tag
  (Vorschlag). Jede Liste ist einzeln abschaltbar.
- Listen liegen **nur** auf dem Volume des Dienstes, nie im Repository oder Image. So wird nichts Fremdes weiterverteilt.
- Übernahme nur nach Prüfung: Datei lesbar, Mindestzahl an Einträgen, keine privaten oder reservierten Bereiche, kein Eintrag größer als `/8`
  (IPv6 `/19`), keine Änderung der Größe um mehr als die Hälfte. Sonst bleibt die letzte gute Fassung.
- Im Speicher als sortierte Adressbereiche, Nachschlagen per binärer Suche. Keine Datenbank. Die Besucher-IP verlässt den Dienst nicht.
- Ausfall: Fehlt eine Liste oder ist sie älter als 7 Tage, zählt das Signal nicht. Kein Besucher wird deshalb abgelehnt. `GET /healthz` zeigt das Alter je Liste.
- Namensnennung (Spamhaus ©-Zeile mit Datum, weitere Quellen) in README und `NOTICE`.

### Wirkung

- **Zuerst nur zählen:** je Liste, wie viele Aufgaben und Lösungen daher kommen, ohne IP.
- Nach einigen Wochen eigene Entscheidung: Treffer erhöhen die Schwierigkeit (Vorschlag: +2 Bits, also etwa viermal so viel Arbeit; mehrere Treffer addieren sich nicht).
- **Nie allein sperren.** Hinter Tor, VPN und Rechenzentrums-Adressen sitzen auch echte Menschen (Firmennetze, Datenschutzdienste).

## 6. Fehlalarm-Budget, Neustart, Update und Ablauf

**Regel:** Läuft der Dienst, lehnen seine Prüfungen einen echten Browser mit ehrlichem Ablauf nie ab. Budget für die CI: null Ablehnungen in
Chromium, Firefox und WebKit, Desktop und Handy-Ansicht, auch nur mit Tastatur, mit gedrosselter CPU und langsamem Netz. Die
Ausnahmen, in denen das nicht gilt, stehen unten.

### Was das Widget dafür tut

- Es erneuert ein Token von selbst nach 4 Minuten (gültig sind 5), auch bei langem Ausfüllen.
- Kommt ein Tab oder Handy aus dem Ruhezustand zurück und das Token ist zu alt, leert es das Feld, löst neu und meldet das neue Token.
- Ist der Dienst nicht erreichbar, versucht es selbst erneut (nach 2, 5, 15 s, dann bei der nächsten Eingabe).
- Es kann beides: sofort lösen und erst auf `execute()`.

**Erneuerung und Rate je IP:** Erneuert wird nur bei sichtbarem Tab und begonnenem Formular, höchstens eine Aufgabe je 4 Minuten und offenem
Formular (dazu die Wiederholungen nach Fehlern). Vorschlag für die Grenzen je IP und 5 Minuten: ab 40 Aufgaben steigt die Schwierigkeit, ab
128 kommt `rate_limited`. 20 Personen in einem gemeinsamen WLAN brauchen etwa 25 bis 40 und bleiben unter der Sperre; höchstens rechnen sie etwas
länger. Wird die Sperre doch erreicht, sieht der Besucher den Text „klappt gerade nicht“ (Abschnitt 7); das gehört zu Entscheidung 5.

### Was Besucher erleben

| Fall | Ablehnung? | Eingaben erhalten? | Neues Lösen |
|---|---|---|---|
| Neustart oder Update zwischen Lösen und Absenden, Dienst wieder da | nein, das Token gilt weiter | ja | nicht nötig |
| Lösen während der Update-Lücke | nein, sofern Absenden erst mit Token geht (Voraussetzung unten) | ja | von selbst, sobald der Dienst da ist |
| **Absenden während der Update-Lücke** | **ja, 503** (Formular steht auf `closed`) | ja, wenn das Formular die Fehlermeldung ohne Neuladen zeigt | von selbst; danach erneut absenden |
| Formular länger als 5 Minuten offen | nein | ja | von selbst nach 4 Minuten |
| Absenden in der Sekunde nach dem Aufwachen, neues Token noch nicht da | nein, sofern Absenden erst mit Token geht (Voraussetzung unten); sonst Ablehnung | ja | läuft bereits |
| **Verbrauchsdatei verloren** (Volume weg, erster Start) | ja, einmalig für offene Tokens | ja, wie oben | nach dem Fehler, dann erneut absenden |

### Statuscode und Text bei Ablehnung

Wie eine Ablehnung beim Besucher ankommt, bestimmt der Server des Betreibers. Vorgabe an ihn: ein abgelehntes oder leeres Token und ein nicht
erreichbarer Dienst sind unterscheidbar (z. B. 412 und 503), die Eingaben bleiben erhalten, und der Text sagt, was zu tun ist. Beispiel:
„Ihre Anfrage wurde nicht angenommen. Ihre Eingaben bleiben erhalten. Bitte prüfen Sie Ihre Angaben und senden Sie noch einmal.“

**Voraussetzung für den Umstieg:** Formulare senden erst mit fertigem Token.

**Bewusste Ausnahmen, Entscheidung 5 in Abschnitt 13:** die Update-Lücke (eine Instanz, `stop-first`; erwartet sind Sekunden, nicht
gemessen), der Verlust der Verbrauchsdatei und sehr viele Besucher hinter einer IP (Rate). Zwei Instanzen würden die Lücke schließen, bräuchten aber gemeinsamen Speicher.

### Prüfliste (vor dem Einsatz grün)

- Neustart zwischen Lösen und Absenden: Annahme. Dasselbe Token ein zweites Mal, auch nach Neustart: `used`.
- Start ohne Verbrauchsdatei: altes Token `before_start`; Datei nicht beschreibbar: 503.
- 20 Besucher hinter einer IP mit offenen Formularen über 15 Minuten: keine `rate_limited`-Antwort.
- Dienst beim Absenden weg: 503, Eingaben da, nach Rückkehr gelingt der zweite Versuch (jedes Formular).
- Mehr als 5 Minuten warten, Tab in den Ruhezustand und zurück: Annahme ohne Zutun.
- Bibliothek: Test zuerst; feste Testvektoren (richtig, falsch signiert, abgelaufen, doppelt, falsche Aktion), die Rust und Widget gemeinsam prüfen.
- Echter E2E: Browser löst, der Server des Betreibers prüft, Einsendung kommt an; Gegenprobe ohne Token wird abgelehnt.

### Zielwert Lösezeit

Auf einem schwachen Handy (Prüfung mit 4-fach gedrosselter CPU und an einem echten älteren Gerät): Median höchstens 1 s, 95 % höchstens
3 s. Ziele, keine Messwerte; werden sie verfehlt, sinkt die Schwierigkeit oder WebAssembly kommt dazu.

### Grenzen

Das alles belegt keine Fehlalarmrate in der echten Welt. FCaptcha hält für eine Grenze von 0,3 % mindestens 334 unabhängige menschliche
Beobachtungen für nötig; so viele haben wir nicht. Darum blockiert kein Wahrscheinlichkeitssignal, und neue Signale laufen zuerst nur mit
(zählen, nicht blockieren), bis eine eigene Entscheidung sie scharf schaltet.

## 7. Barrierefreiheit (WCAG 2.2, EAA/BFSG)

- Kein Bilder-, Ton- oder Denkrätsel, keine Pflichtbedienung: Das Widget arbeitet unsichtbar.
- Solange alles klappt, ist nichts zu sehen. Sonst steht im Widget-Platz eine Zeile (`aria-live`), in der Schriftfarbe der Seite, nie nur farblich:

| Zustand | Wortlaut für Besucher |
|---|---|
| dauert länger als 1 s | „Sicherheitsprüfung läuft …“ |
| fertig, nachdem die Zeile sichtbar war | „Sicherheitsprüfung abgeschlossen.“ |
| Dienst nicht erreichbar, neuer Versuch folgt | „Die Sicherheitsprüfung klappt gerade nicht. Ihre Eingaben bleiben erhalten, wir versuchen es gleich noch einmal.“ |
| mehrfach gescheitert | „Die Sicherheitsprüfung ist nicht möglich. Bitte rufen Sie uns an oder schreiben Sie uns eine E-Mail.“ |

- Lösen beginnt, sobald jemand das Formular benutzt, damit beim Absenden nicht gewartet werden muss.
- Ohne JavaScript oder bei Ausfall: Telefonnummer und E-Mail-Adresse als anderer Weg.
- Prüfen: Tastatur, VoiceOver, 200 % Zoom, reduzierte Bewegung, hell und dunkel (falls je eine sichtbare Anzeige dazukommt).
- Ob und in welchem Umfang das Barrierefreiheitsstärkungsgesetz für eine Website gilt, ist hier nicht beurteilt.

## 8. Turnstile-Umstiegsschicht (optional, empfohlen)

Viele Websites nutzen nur wenige Teile von Turnstile. Die Schicht bietet genau diese:

- Skript `/turnstile/v0/api.js` (auch mit `?render=explicit`),
- `turnstile.render()` mit `sitekey`, `execution: 'execute'`, `callback`, `error-callback`, `expired-callback`; dazu `execute()` und `reset()`,
- die Attribute `data-sitekey`, `data-action`, `data-callback` und das versteckte Feld `cf-turnstile-response`,
- `/turnstile/v0/siteverify` (Eingabe `secret`, `response`; Antwort `success`, `error-codes`, `hostname`, `action`).

Nicht angeboten: sichtbare Varianten, `cData`, Idempotenzschlüssel, reCAPTCHA-Endpunkte. Die Schicht ist nur eine Übersetzung auf `/v1/`.

## 9. Einbindung in einen Formular-Server

- Anbieter je Formular wählbar (`turnstile`, `eigen`, `aus`); ohne Angabe bleibt alles wie bisher.
- Die Adresse des Dienstes setzt nur der Betreiber, nie das Formular (sonst wäre sie ein Weg für Server-Side Request Forgery).
- Der Server prüft zusätzlich `hostname` und `action`, mit kurzer Frist (Vorschlag 10 s).
- Dienst nicht erreichbar: Standard ist ablehnen (503 mit `Retry-After`), nicht ungeprüft annehmen.
- Schlüssel je Anbieter getrennt ablegen, damit Zurückschalten jederzeit geht.

## 10. Betrieb

- Eigenes Repository, Container-Image für `linux/amd64` und `linux/arm64`.
- Docker Swarm oder Compose, Healthcheck. Eine Replik, Update `stop-first`; während des Updates ist der Dienst kurz weg (Folgen in Abschnitt 6).
  Die Verbrauchsdatei und die IP-Listen liegen auf einem lokalen Volume, der Dienst ist deshalb an einen Knoten gebunden.
- Secrets (Signaturschlüssel, Secrets je Website) nie im Image oder in Logs.
- Das Widget liefert der Dienst selbst aus; eine Content-Security-Policy der Website braucht seine Domain.
- Hinter einem Reverse Proxy nur dessen Weitergabe der Besucher-IP vertrauen. Zählerpfade nicht öffentlich.

## 11. Umstieg

1. Dienst bauen und intern betreiben; Turnstile bleibt unverändert.
2. Formular-Server: Anbieter je Formular, Standard unverändert.
3. Testlauf mit einem Testformular.
4. Ein Formular umstellen: zuerst „Absenden erst mit Token“, dann Skriptadresse und Anbieter im selben Zeitfenster, mit Rückweg.
5. Einige Wochen Spam und Beschwerden beobachten, dann weitere Formulare. Erst danach Turnstile-Schlüssel entfernen.

**Abbruchkriterium:** deutlich mehr Spam als mit Turnstile oder gemeldete echte Besucher, die nicht durchkommen → zurück zu Turnstile.

## 12. Pakete (erst nach Freigabe)

1. Bibliothek `pruefung` mit Testvektoren.
2. Dienst mit API und Raten.
3. IP-Listen: Laden, Prüfen, Zählen.
4. Widget samt Umstiegsschicht und Browsertests.
5. Image und Stack.
6. Anbindung im Formular-Server, mit E2E.

## 13. Offene Entscheidungen

1. Reicht der bewusst schwächere Schutz (Abschnitt 1)? **Empfehlung:** ja, als Versuch mit Rückweg, zuerst ein Formular.
2. Verhaltenssignale? **Empfehlung:** nicht bauen, bis es ein konkretes Spamproblem gibt.
3. Umstiegsschicht? **Empfehlung:** ja, schmal wie in Abschnitt 8.
4. IP-Listen: nur zählen oder gleich erschweren? **Empfehlung:** erst zählen.
5. Ausnahmen von „nie abgelehnt“ (Abschnitt 6): kurze Update-Lücke, Verlust der Verbrauchsdatei, Rate je IP. **Empfehlung:** hinnehmen.
   Alternative: bei Ausfall ungeprüft annehmen (keine Ablehnung, aber Spam während der Lücke).

