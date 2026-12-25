# torwache: Konzept für einen eigenen Turnstile-Ersatz in Rust

Stand 23.12.2026, Fassung 5 mit **Nachtrag „Einbettung und Eigenbetrieb“** (Abschnitt 15). **Gebaut und getestet:** der Kern
(`verification`) samt Einbettungsschnittstelle, der Dienst mit SQLite-Datenbank, Verwaltungs-API, MCP und Statistik, IP-Listen, Widget,
Management-PWA, Image und Stack für Compose und Swarm (Branch `deploy`). Der erste Einbau in ein Gastsystem (Newsletter) ist gemergt.
**Offen:** die Baukarten in Abschnitt 15; die Anbindung ist nur im alten Formular-Server (PHP) gebaut, nicht gemergt und nicht ausgerollt.
Die Entscheidungen stehen in Abschnitt 14 und in `docs/entscheidungen.md`. Zahlen zur Wirkung sind Festlegungen oder Vorschläge, keine Messwerte.

Öffentliches Repository: <https://github.com/MagicalWig34653/torwache>

**Neu gegenüber Fassung 4 (Linos Wunsch nach dem Lesen):** Erkennungsmechanismen **und** IP-Listen lassen sich **je Einbindung** (Formular bzw.
Mandant) einzeln ein- und ausschalten und einstellen: neuer Abschnitt 6 mit Standardwerten, Vererbung, Datenmodell, Oberfläche, Wirkung auf
Ablehnungen und einem Beispiel mit zwei Einbindungen; die Fragen dazu stehen als Entscheidungen 6 bis 11 in Abschnitt 14. Dadurch rücken die früheren
Abschnitte 6 bis 13 um eins nach hinten. Der Rest ist unverändert gegenüber Fassung 4 (Fassung 4 war: serifenlose Schrift, eigenes öffentliches Projekt,
Abschnitt 5 zu IP-Listen).

## Kurzfassung

- Eigenes Projekt, ein Rust-Dienst im Container, dazu ein kleines JavaScript-Widget ohne Framework. Kein fremder Code.
- Ehrliches Ziel: einfache Bots und Massenversand teuer und auffällig machen. Ein gut gebauter KI-Agent in einem echten Browser kommt durch.
- Version 1 blockiert nur nach **nachprüfbaren** Regeln (Signatur, Rechenaufgabe, Alter, Einmaligkeit, Rate; dazu ein **Mindestalter**: zwischen Ausgabe der Aufgabe und Lösung müssen etwa 1,5 s liegen). Kein Verhaltens-Score, der echte Menschen aussperren kann.
- Offene IP-Listen (Tor, Rechenzentren, Spamhaus DROP) ersetzen nur einen kleinen Teil von Cloudflares IP-Wissen. Sie werden zuerst nur gezählt und sperren nie (Abschnitt 5).
- **Je Einbindung einstellbar:** jeder Erkennungsmechanismus und jede IP-Liste (aus, zählen, erschweren), mit Standardwerten des Dienstes und Vererbung; Abschnitt 6.
- Eigene API unter `/v1/`; dazu eine schmale Turnstile-Umstiegsschicht.
- Neustart und Ablauf führen zu keiner Ablehnung durch alte Tokens; beim Update bleibt eine kurze Ausfalllücke (Abschnitt 7).
- Entscheidungen (beschlossen am 07.12.2026): Abschnitt 14.
- **Nachtrag 20.12.2026:** ein Kern für zwei Betriebsarten, eingebettet (zuerst im Newsletter-System, Pilot) und eigenständig mit eigener Datenbank, Management-PWA und API; Schalter und Statistik je Eingangsweg. Nach der Vorgabe vom 21.12. sollen die Formulare die eigenständige Torwache nutzen; die Anbindung ist nur im alten Formular-Server (PHP) gebaut, noch nicht gemergt und nicht ausgerollt (Abschnitt 15).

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

- `crates/verification` (Bibliothek): der ganze Ablauf ohne Netzwerk und Datenbank: Aufgabe, Lösung, Token, Einstellungen je Einbindung, Rate,
  IP-Listen und Statistik, mit festen Testvektoren. Speichern tut ein `Store`, den Dienst oder Gastsystem mitbringen.
- `crates/service` (Programm `torwache`): öffentliche HTTP-Wege, SQLite, Verwaltungs-API und MCP, Laden der IP-Listen, Auslieferung des Widgets.
- `crates/verification/widget/api.js`: eine JavaScript-Datei samt Web Worker, ohne Framework und Build-Kette. Das Widget ist zwangsläufig
  JavaScript; „eine Sprache“ gilt für Server und Prüfbibliothek. Rust nach WebAssembly erst, wenn Messungen auf schwachen Handys es verlangen
  (es bräuchte zusätzlich eine gelockerte Content-Security-Policy).

**Zustand:** **eine** Instanz mit **einer SQLite-Datei** auf einem Volume (`TORWACHE_DB_FILE`, WAL, `synchronous=FULL`), kein Redis
(ADR 20.12. „SQLite für den Eigenbetrieb“). Darin liegen Einbindungen und Vorgaben, die verbrauchten Tokens und die Statistik. Aufgaben und
Tokens sind signiert; der Schlüssel liegt als Docker-Secret vor und bleibt über Neustarts gleich. Ein Token steht auf der Platte, **bevor** der
Dienst „erfolgreich“ antwortet. So bleiben offene Tokens nach einem Neustart gültig, ohne dass ein verbrauchtes wieder gilt. Eine neue
Datenbank lehnt Aufgaben von vor ihrem Anlegen ab; eine beschädigte stoppt den Start, sie wird nicht still ersetzt. Lässt sich nicht
schreiben, antwortet der Dienst „nicht verfügbar“ (503) statt „ungültig“. Mehrere Instanzen sind nicht vorgesehen. Eingebettet speichert
statt dessen das Gastsystem (Abschnitt 15).

**Grenzen:** höchstens 100 000 verbrauchte Tokens, je Eintrag bis zum Ablauf; ist die Liste voll, wird abgelehnt statt Altes verdrängt.
Aufgaben selbst werden nicht gespeichert (signiert, zustandslos). Die Rate je IP liegt nur im Arbeitsspeicher.

## 3. Ablauf und eigene API

1. `POST /v1/challenge` mit `sitekey`, `action` → signierte Aufgabe (Zufallswert, Schwierigkeit, Ausstellzeit, Ablauf, erlaubter Host).
2. Der Web Worker sucht eine Zahl, deren SHA-256 mit der Aufgabe genügend führende Nullbits hat.
3. `POST /v1/solve` → Token (signiert, 5 Minuten, einmalig).
4. Das Formular sendet das Token mit. Der Server des Betreibers ruft `POST /v1/verify` mit `secret`, `token`, erwarteter `action` auf.
5. Antwort: `success`, `reason`, `hostname`, `action`, `issued_at`. Der Aufruf verbraucht das Token.

- Je Einbindung (Website, Formular oder Mandant) ein Schlüsselpaar (öffentlicher `sitekey`, geheimes `secret`) und eine Liste erlaubter Hostnamen (geprüft am `Origin` der Aufgabe).
- `action` trennt Formulare, damit ein Token des Kontaktformulars nicht für ein anderes Formular gilt.
- Fehlergründe sind feste Kennungen (`expired`, `used`, `bad_signature`, `wrong_action`, `bad_secret`, `before_start` für Aufgaben von vor dem Anlegen der Datenbank, `too_early` für zu früh gelöste Aufgaben bei `/v1/solve`, dazu `bad_solution`, `bad_sitekey`, `bad_origin`, `bad_request`, `unavailable`); keine Details über Signale.
- `GET /healthz`; die Zahlen je Ergebnis und Einbindung (ohne IP) liefert die Verwaltung.
- Verwaltet wird über Verwaltungs-API und MCP auf eigener Adresse (Abschnitt 6); Secrets bleiben Dateien. Für Menschen gibt es dazu die Management-PWA (Abschnitt 15).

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
| Proof-of-Work (SHA-256, Start etwa 2^18 Versuche) | Bremse, kein Beweis | native Rechner sind um Größenordnungen schneller als Handys; FCaptcha selbst nennt ihn eher Zeit- als Kostenschranke | blockiert |
| Rate je IP, steigende Schwierigkeit | taugt | vom Server gesehen; Vorsicht bei geteilten IPs (Mobilfunk, Firmen-WLAN), darum erst erschweren, dann bremsen | erschwert/bremst |
| `navigator.webdriver` und `HeadlessChrome` im User-Agent (seit 22.12.) | billiger Hinweis | Selbstauskunft, fängt nur nachlässige Automation | nur zählen |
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
- Im Speicher als sortierte Adressbereiche, Nachschlagen per binärer Suche. Die Listen stehen nicht in der Datenbank. Die Besucher-IP verlässt den Dienst nicht.
- Ausfall: Fehlt eine Liste oder ist sie älter als 7 Tage, zählt das Signal nicht. Kein Besucher wird deshalb abgelehnt. `GET /healthz` zeigt das Alter je Liste.
- Namensnennung (Spamhaus ©-Zeile mit Datum, weitere Quellen) in README und `NOTICE`.

### Wirkung

- **Zuerst nur zählen:** je Liste, wie viele Aufgaben und Lösungen daher kommen, ohne IP.
- Nach einigen Wochen eigene Entscheidung: Treffer erhöhen die Schwierigkeit (Vorschlag: +2 Bits, also etwa viermal so viel Arbeit; mehrere Treffer addieren sich nicht).
- **Nie allein sperren.** Hinter Tor, VPN und Rechenzentrums-Adressen sitzen auch echte Menschen (Firmennetze, Datenschutzdienste).
- **Modus je Einbindung:** Welche Liste in welcher Einbindung aus, zählend oder erschwerend läuft, steht in Abschnitt 6; hier gelten die Standardwerte.

## 6. Einstellungen je Einbindung (neu in Fassung 5)

**Beschluss (Lino, 06.12.):** Erkennungsmechanismen **und** IP-Listen lassen sich je Einbindung einzeln einstellen. Eine **Einbindung** ist ein
Formular bzw. ein Mandant: ein `sitekey` mit eigenem Secret und eigenen Hostnamen (Abschnitt 3). Wer zwei Formulare unterschiedlich schützen will,
legt zwei Einbindungen an. Abschnitt 4 und 5 beschreiben die **Standardwerte**; hier steht, wie eine Einbindung davon abweicht.

### Was einstellbar ist

| Mechanismus | Klasse | Modi | Parameter (Standard = Vorschlag) |
|---|---|---|---|
| Signatur, Ablauf, Einmaligkeit, Bindung an Website und Aktion | Grundlage | **fest an** | keine; ohne sie gibt es kein Token |
| Mindestalter | prüft hart | `on`, `off` | `seconds` = 1,5 (Bereich 0,5 bis 5) |
| Proof-of-Work | Bremse | immer an | `bits` = 18 (Bereich 10 bis 22) |
| Rate je IP | Bremse | `on`, `off` | `window_s` = 300, `raise_at` = 40 (+2 Bit), `slow_at` = 128 (+4 Bit); ab 4 × `slow_at` in einer Stunde ebenfalls +4 Bit |
| Automationsmerker (`navigator.webdriver`) | weiches Signal | `off`, `count`, `raise` | `extra_bits` = 2; Standardmodus `count` |
| IP-Liste Tor | weiches Signal | `off`, `count`, `raise` | `extra_bits` = 2; Standardmodus `count` |
| IP-Liste Spamhaus DROP | weiches Signal | `off`, `count`, `raise` | wie oben |
| IP-Liste Rechenzentren | weiches Signal | `off`, `count`, `raise` | wie oben |
| Schalter `active` (ganze Einbindung) | Ausschalter | `on`, `off` | Standard `on`; `off`: kein Token verlangt, Zustand `off` (Abschnitt 15) |
| Ausnahmeliste (eigene Adressen, z. B. Büro) | Ausnahme | Liste von Netzen, leer | Treffer: weiche Signale und Rate bleiben außen vor (Entscheidung 9) |

- **Aus** heißt: Der Mechanismus wird nicht ausgewertet, nicht gezählt und kann nichts ablehnen.
- **Zählen** heißt: Treffer erhöhen nur einen Zähler (je Einbindung und Mechanismus, ohne IP).
- **Erschweren** heißt: Die Aufgabe bekommt `extra_bits` mehr; mehrere weiche Treffer wirken nicht addiert, es gilt der größte Zuschlag.
  Zusammen mit der Rate ist der Gesamtzuschlag auf 6 Bits begrenzt, und kein Zuschlag führt über 22 Bit.
  Seit 22.12.2026: Kommen von einer erschwerenden IP-Liste insgesamt `rate.slow_at` Aufgaben je Fenster, gilt für ihre Adressen 4 Bits.
- **Sperren durch eine IP-Liste gibt es nicht** (Entscheidung 8). Ablehnen können nur Mindestalter und Rate, wie in Version 1.

### Standardwerte und Vererbung

Drei Stufen, jeweils **je Feld** (nicht je Abschnitt) überschrieben:

1. **Eingebaut:** die Vorschläge aus Abschnitt 4 und 5, im Code fest. Ohne jede Einstellung verhält sich der Dienst wie in Fassung 4.
2. **Dienst** (Vorgaben, `[defaults]`): gilt für alle Einbindungen, die nichts anderes sagen.
3. **Einbindung** (`integration.<name>`): nur die abweichenden Felder. Was fehlt, wird geerbt. Listen (`hosts`, `exempt_ips`) werden ersetzt, nicht zusammengelegt.

Weitere Regeln:

- **Quellen und Takt der IP-Listen** (Adresse, Aktualisierung, Prüfung der Dateien) sind **Dienst-Sache** (Abschnitt 5). Eine Einbindung wählt nur
  den Modus je Liste. Eine Liste, die der Dienst abgeschaltet hat und nicht lädt, kann weder `[defaults]` noch eine Einbindung einschalten; das ist ein
  Startfehler. Ohne Eintrag ist eine solche Liste `off`.
- **Tippfehler fallen auf:** unbekannte Schlüssel, Werte außerhalb der Bereiche, doppelte `sitekey` und unbrauchbare `hosts` werden mit
  Fehlertext abgelehnt. Beim Import der Startdatei scheitert dann der Start; über API und MCP ändert sich nichts (ADR 21.12. „Hosts und Sitekey“).
- **Schutzgrenzen:** Die Grundlage (Signatur bis Bindung) ist nicht abschaltbar. Weicht eine Einbindung nach unten ab (Mindestalter oder Rate `off`),
  läuft der Dienst weiter, schreibt eine Warnung ins Log und zeigt `weakened` in `GET /healthz` (Entscheidung 10).
- **Wirkt sofort für neue Aufgaben.** Schwierigkeit und Mindestalter stehen in der signierten Aufgabe; eine schon ausgegebene Aufgabe und
  ein offenes Token gelten mit den Werten von damals weiter. Eine Änderung kann so keinen offenen Besucher ablehnen (Abschnitt 7).
- Geheimnisse (Signaturschlüssel, `secret` je Einbindung) stehen **nie** in Datenbank oder Startdatei, nur der Pfad zur Secret-Datei.

### Datenmodell (Startdatei, Namen erfunden)

Die Einstellungen liegen in der Datenbank. Eine **neue** Datenbank übernimmt einmal, streng geprüft und in einem Schritt, die Startdatei
`TORWACHE_CONFIG` in dieser Form; danach wird sie nicht mehr gelesen, liegt sie noch da, warnt der Dienst beim Start (ADR 20.12.
„Übernahme der Konfigurationsdatei“). Dieselben Feldnamen gelten in API und MCP.

```toml
[defaults]
min_age      = { mode = "on", seconds = 1.5 }
pow          = { bits = 18 }
rate         = { mode = "on", window_s = 300, raise_at = 40, slow_at = 128 }
automation   = { mode = "count" }
ip_lists     = { tor = "count", spamhaus_drop = "count", datacenter = "count" }

[integration.contact]               # public contact form
sitekey      = "sk_contact_0001"
secret_file  = "/run/secrets/contact_secret"
hosts        = ["www.example.org"]
ip_lists     = { tor = "raise" }          # the rest is inherited

[integration.partner]               # form for partner companies, often via VPN
sitekey      = "sk_partner_0002"
secret_file  = "/run/secrets/partner_secret"
hosts        = ["partner.example.org"]
ip_lists     = { tor = "off", datacenter = "off", spamhaus_drop = "count" }
rate         = { raise_at = 120, slow_at = 400 }
exempt_ips   = ["192.0.2.0/24"]
```

Je Einbindung gehören dazu: Name, `sitekey`, Verweis auf das Secret, erlaubte `hosts` und die abweichenden Einstellungen.

### Wo wird es eingestellt, und was sieht man?

- **Verwaltungs-API und MCP** auf eigener Adresse (`TORWACHE_ADMIN_ADDRESS`, Standard `127.0.0.1:8081`), Zugang nur mit Admin-Token aus
  einer Datei; ohne Datei ist die Verwaltung aus. Beide führen dieselben Vorgänge aus: Einbindungen ansehen, anlegen, ändern (`PATCH` als JSON
  Merge Patch, `null` nimmt einen Wert zurück), löschen, Vorgaben ändern, Statistik lesen (ADR 20.12. „Verwaltung über API und MCP“; Wege und
  Werkzeuge stehen im README). Einen zweiten Weg zum Ändern gibt es nicht.
- **Vorschau:** `?dry_run=true` zeigt das Ergebnis, ohne zu speichern. Eine Änderung wirkt sofort für neue Aufgaben, ohne Neustart.
- **Kontrolle:** Die Antwort nennt je Einbindung jeden geltenden Wert mit seiner **Herkunft** (eingebaut, Vorgaben, Einbindung), damit klar ist,
  was geerbt und was eigen ist.
- **Zahlen** je Einbindung und Mechanismus über die Verwaltung; `GET /healthz` zeigt je Einbindung nur `ok`, `weakened`, `off` oder
  `secret_missing` (Secret-Datei fehlt; nur diese Einbindung nimmt nichts an).
- **Für Menschen** gibt es die Management-PWA auf derselben API (Abschnitt 15, ersetzt Entscheidung 7); Tastatur, VoiceOver, hell und dunkel
  gelten dort.

### Wirkung auf Statuscodes und Texte bei Ablehnung

Die Einstellungen ändern, **wann** etwas passiert, nicht **wie** es nach außen aussieht: Ablehnungsgründe, Statuscodes und Besuchertexte sind in allen Einbindungen gleich.

| Mechanismus, Modus | Folge | Antwort des Dienstes | Besucher sieht |
|---|---|---|---|
| beliebig, `off` | keine | entfällt; der Grund kann nicht mehr auftreten | nichts |
| weich, `count` | nur Zähler | keine Änderung | nichts |
| weich (`raise`) oder Rate (ab `raise_at`, ab `slow_at` deutlich mehr) | mehr Rechenzeit | Aufgabe mit höherem `bits` | Zeile „Sicherheitsprüfung läuft …“, wenn es über 1 s dauert (Abschnitt 8) |
| Mindestalter, `on`, zu früh gelöst | abgelehnt | `/v1/solve`: 400, `too_early` (feste Kennung, Abschnitt 3); Widget wartet und löst von selbst neu | meist nichts |
| Token ungültig (Grundlage) | abgelehnt | `/v1/verify`: `success: false` mit festem Grund (Abschnitt 3) | Text des Servers des Betreibers (Abschnitt 7: 412 bzw. 503) |

- Welche Gründe in einer Einbindung überhaupt vorkommen, folgt aus ihren Schaltern: Mit Rate `off` gibt es dort nie `rate_raised` und `rate_slowed`.
- **Texte je Einbindung:** Der Dienst liefert keine Besuchertexte. Die Seite setzt den Hinweis mit Telefon und E-Mail selbst (z. B. `data-hint`),
  weil er auch bei ausgefallenem Dienst erscheinen muss. So braucht der Dienst keine Kontaktdaten der Kunden.
- Das Fehlalarm-Budget (Abschnitt 7) wird mit den **Standardwerten und mit jeder Beispieldatei des Repos** geprüft. Eigene Werte außerhalb davon
  verantwortet der Betreiber; deshalb die Warnung bei Abweichung nach unten.

### Beispiel: zwei Einbindungen, derselbe Besucher

| Besucher | `contact` (Tor erschweren) | `partner` (Listen aus, höhere Rate) |
|---|---|---|
| Privatanschluss, normal | 18 Bit, nichts weiter | 18 Bit, nichts weiter |
| Tor-Ausgang | **20 Bit** (+2), Zähler `tor` +1 | 18 Bit, kein Zähler für Tor (aus) |
| Rechenzentrums-IP (VPN der Partnerfirma) | 18 Bit, Zähler `datacenter` +1 (nur zählen) | 18 Bit, kein Zähler (aus) |
| 60 Aufgaben in 5 Minuten hinter einer IP | ab 40 schwerer, nicht abgelehnt | unverändert, erst ab 120 schwerer |
| 150 Aufgaben in 5 Minuten | ab 128: **22 Bit** (+4), nicht abgelehnt | unverändert, ab 400 deutlich schwerer |
| Adresse aus `192.0.2.0/24` (Ausnahmeliste) | keine Ausnahmeliste: gilt wie jede andere Adresse | weiche Signale und Rate außen vor |

### Prüfliste (zusätzlich zu Abschnitt 7)

- Auflösung Eingebaut, Dienst, Einbindung als reine Funktion der Bibliothek, **Test zuerst**, mit festen Testvektoren: Feld geerbt, Feld überschrieben, Liste ersetzt, unbekannter Schlüssel, Wert außerhalb des Bereichs, abgeschaltete Liste in einer Einbindung.
- Echter E2E mit zwei Einbindungen: derselbe Test-Tor-Eintrag (aus einer Testdatei, nicht aus dem Netz) ergibt in `contact` mehr Bits, in `partner` keine Änderung; Rate ab 40 und ab 128 je Einbindung; Gegenprobe mit Token der anderen Einbindung: `wrong_action` bzw. `bad_secret`.
- Änderung mit falschem Wert über API oder MCP: abgelehnt, alte Einstellung bleibt, offene Tokens gelten weiter.
- Fehlalarm-Lauf der CI (Abschnitt 7) einmal je Beispieldatei.

## 7. Fehlalarm-Budget, Neustart, Update und Ablauf

**Regel:** Läuft der Dienst, lehnen seine Prüfungen einen echten Browser mit ehrlichem Ablauf nie ab. Budget für die CI: null Ablehnungen in
Chromium, Firefox und WebKit, Desktop und Handy-Ansicht, auch nur mit Tastatur, mit gedrosselter CPU und langsamem Netz. Die
Ausnahmen, in denen das nicht gilt, stehen unten.

### Was das Widget dafür tut

- Es erneuert ein Token von selbst nach 4 Minuten (gültig sind 5), auch bei langem Ausfüllen.
- Kommt ein Tab oder Handy aus dem Ruhezustand zurück und das Token ist zu alt, leert es das Feld, löst neu und meldet das neue Token.
- Ist der Dienst nicht erreichbar, versucht es selbst erneut (nach 2, 5, 15 s, dann bei der nächsten Eingabe).
- Es kann beides: sofort lösen und erst auf `execute()`.

**Erneuerung und Rate je IP:** Erneuert wird nur bei sichtbarem Tab und begonnenem Formular, höchstens eine Aufgabe je 4 Minuten und offenem
Formular (dazu die Wiederholungen nach Fehlern). Grenzen je IP und 5 Minuten: ab 40 Aufgaben 2 Bit mehr, ab 128 Aufgaben
4 Bit mehr (etwa die 16-fache Arbeit). Dasselbe gilt ab 4 × `slow_at` (512) Aufgaben je IP in einer Stunde, sonst
zahlte ein Versender, der knapp unter 128 je 5 Minuten bleibt, nie den hohen Preis; die IP bleibt dafür höchstens eine
Stunde im Speicher. **Abgelehnt wird über die Rate niemand:** Hinter einer Adresse können Menschen und ein Massenversender
zugleich sitzen (Firmen- und Mobilfunknetze). 20 Personen in einem gemeinsamen WLAN brauchen etwa 25 bis 40 Aufgaben; höchstens rechnen sie etwas
länger. Sendet über dieselbe Adresse jemand massenhaft, rechnen auch sie die schwere Aufgabe (auf schwachen Geräten einige Sekunden, bis zu eine Stunde lang), kommen aber durch.

**Verteilter Versand:** Viele Adressen mit je wenigen Aufgaben bleiben unter jeder Grenze je IP. Sichtbar ist nur die Summe
je Einbindung, gemessen an zwei Zeiträumen: eine Stunde mit mindestens 100 Aufgaben und mindestens dem Dreifachen der
üblichen Spitzenstunde, sonst die letzten 24 Stunden mit mindestens 300 Aufgaben und mindestens dem Dreifachen eines
üblichen Tages (jeweils Median der letzten 7 Tage, ab einem vollen Tag Verlauf davor). Beides steht als `surge` in der
Statistik und im Log. Das meldet nur, es erschwert nichts, denn eine Welle kann auch eine Aktion mit echten Menschen sein,
und braucht keine IP-Adressen. **Nicht erreichbar** bleibt: was zusammen mit den echten Besuchern unter dem Dreifachen
des Üblichen bleibt, oder unter 100 je Stunde und zugleich unter 300 in 24 Stunden; ein langsames Anwachsen oder eine Welle,
die länger als vier Tage dauert (sie wird selbst zum Üblichen, bei wenig Verlauf auch früher); und die Zuordnung, welche
Anfragen der Welle von Bots stammen. Botnetze über Privatanschlüsse erkennt Torwache ohne fremde Netzdaten nicht.

### Was Besucher erleben

| Fall | Ablehnung? | Eingaben erhalten? | Neues Lösen |
|---|---|---|---|
| Neustart oder Update zwischen Lösen und Absenden, Dienst wieder da | nein, das Token gilt weiter | ja | nicht nötig |
| Lösen während der Update-Lücke | nein, sofern Absenden erst mit Token geht (Voraussetzung unten) | ja | von selbst, sobald der Dienst da ist |
| **Absenden während der Update-Lücke** | **ja, 503** (Formular steht auf `closed`) | ja, wenn das Formular die Fehlermeldung ohne Neuladen zeigt | von selbst; danach erneut absenden |
| Formular länger als 5 Minuten offen | nein | ja | von selbst nach 4 Minuten |
| Absenden in der Sekunde nach dem Aufwachen, neues Token noch nicht da | nein, sofern Absenden erst mit Token geht (Voraussetzung unten); sonst Ablehnung | ja | läuft bereits |
| **Datenbank verloren** (Volume weg, erster Start) | ja, einmalig für offene Tokens | ja, wie oben | nach dem Fehler, dann erneut absenden |

### Statuscode und Text bei Ablehnung

Wie eine Ablehnung beim Besucher ankommt, bestimmt der Server des Betreibers. Vorgabe an ihn: ein abgelehntes oder leeres Token und ein nicht
erreichbarer Dienst sind unterscheidbar (z. B. 412 und 503), die Eingaben bleiben erhalten, und der Text sagt, was zu tun ist. Beispiel:
„Ihre Anfrage wurde nicht angenommen. Ihre Eingaben bleiben erhalten. Bitte prüfen Sie Ihre Angaben und senden Sie noch einmal.“

**Voraussetzung für den Umstieg:** Formulare senden erst mit fertigem Token.

**Bewusste Ausnahmen, Entscheidung 5 in Abschnitt 14:** die Update-Lücke (eine Instanz, `stop-first`; erwartet sind Sekunden, nicht
gemessen) und der Verlust der Datenbank. Die frühere dritte Ausnahme (Rate je IP) ist seit 22.12.2026 entfallen. Zwei Instanzen würden die Lücke schließen, bräuchten aber gemeinsamen Speicher.

### Prüfliste (vor dem Einsatz grün)

- Neustart zwischen Lösen und Absenden: Annahme. Dasselbe Token ein zweites Mal, auch nach Neustart: `used`.
- Start mit neuer Datenbank: Aufgabe von davor `before_start`; Datenbank nicht beschreibbar: 503; beschädigte Datenbank: Start scheitert.
- 20 Besucher hinter einer IP mit offenen Formularen über 15 Minuten: keine Ablehnung. Dasselbe, während die Adresse massenhaft Aufgaben abruft.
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

## 8. Barrierefreiheit (WCAG 2.2, EAA/BFSG)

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

## 9. Turnstile-Umstiegsschicht (optional, empfohlen)

Viele Websites nutzen nur wenige Teile von Turnstile. Die Schicht bietet genau diese:

- Skript `/turnstile/v0/api.js` (auch mit `?render=explicit`),
- `turnstile.render()` mit `sitekey`, `execution: 'execute'`, `callback`, `error-callback`, `expired-callback`; dazu `execute()`, `reset()`, `remove()`, `getResponse()` und `isExpired()`,
- die Attribute `data-sitekey`, `data-action`, `data-callback` und das versteckte Feld `cf-turnstile-response`,
- `/turnstile/v0/siteverify` (Eingabe `secret`, `response`; Antwort `success`, `error-codes`, `hostname`, `action`).

Nicht angeboten: sichtbare Varianten, `cData`, Idempotenzschlüssel, reCAPTCHA-Endpunkte. Die Schicht ist nur eine Übersetzung auf `/v1/`.

## 10. Anbindung an einen Formular-Server

Nach der Vorgabe vom 21.12.2026 soll der Formular-Server die eigenständige Torwache nutzen; die Anbindung ist im alten Formular-Server (PHP) gebaut, noch nicht
gemergt und nicht ausgerollt, der neue fehlt noch (Abschnitt 15, „Formular-Backend“). Ein eingebautes Modul
kommt später, der Weg ist offen. Die Punkte unten sind die Vorlage für beides, nicht der Stand der Anbindung.

- Anbieter je Formular wählbar (`turnstile`, `own`, `off`); ohne Angabe bleibt alles wie bisher.
- Die Adresse des Dienstes setzt nur der Betreiber, je Formular oder für die ganze Installation, nie eine Einsendung oder wer nur das
  Formular bearbeitet (sonst wäre sie ein Weg für Server-Side Request Forgery). Diese Regel gilt auch für die gebaute Anbindung.
- Der Server prüft zusätzlich `hostname` und `action`, mit kurzer Frist (Vorschlag 10 s).
- Dienst nicht erreichbar: Standard ist ablehnen (503 mit `Retry-After`), nicht ungeprüft annehmen.
- Schlüssel je Anbieter getrennt ablegen, damit Zurückschalten jederzeit geht.

## 11. Betrieb

Gebaut; die Anleitung steht in `docs/deployment.md`.

- Container-Image für `linux/amd64` und `linux/arm64`. Das öffentliche Paket `ghcr.io/magicalwig34653/torwache` baut `publish.yml` bei jedem Push auf `main`
  und bei `v*`-Tags (ADR 23.12.). Ein Push rollt nichts aus.
- Compose (`deploy/stack.yml`) oder Swarm (`deploy/swarm/`, ausgerollt nur über `scripts/swarm-deploy.sh`); Secrets liegen nie im Image,
  Healthcheck im Image. Ein Port wird nur geöffnet, wenn `TORWACHE_PORT` gesetzt ist. Eine Replik, Update `stop-first`; während des
  Updates ist der Dienst kurz weg (Folgen in Abschnitt 7). Anleitung für Swarm: `docs/BETRIEB.md` (ADR 23.12. „Deployment wie die Vorlage“).
- **Branch `deploy`:** enthält nur die Betriebsdateien, nichts vom Quelltext und nichts vom Verlauf von `main`. Der Workflow erzeugt ihn aus
  `main` und hängt Änderungen als neuen Commit an, damit ein Server per Fast-Forward aktualisiert; `update.sh` holt auf dem Server nur den
  neuesten Stand (ADR 20.12. „Betriebsdateien aus main“).
- Datenbank und IP-Listen liegen auf einem lokalen Volume, der Dienst ist deshalb an einen Knoten gebunden. Sicherung: Dienst stoppen, Volume
  kopieren. `SIGTERM` beendet sauber.
- Secrets (Signaturschlüssel, Admin-Token, Secrets je Website) nie im Image oder in Logs.
- Das Widget liefert der Dienst selbst aus; eine Content-Security-Policy der Website braucht seine Domain.
- Hinter einem Reverse Proxy mit TLS nur dessen Weitergabe der Besucher-IP vertrauen (`TORWACHE_PROXIES`). Die Verwaltung (Port 8081) nicht
  öffentlich weiterleiten.

## 12. Umstieg

1. Dienst bauen und intern betreiben; Turnstile bleibt unverändert.
2. Formular-Server: Anbieter je Formular, Standard unverändert.
3. Testlauf mit einem Testformular.
4. Ein Formular umstellen: zuerst „Absenden erst mit Token“, dann Skriptadresse und Anbieter im selben Zeitfenster, mit Rückweg.
5. Einige Wochen Spam und Beschwerden beobachten, dann weitere Formulare. Erst danach Turnstile-Schlüssel entfernen.

**Abbruchkriterium:** deutlich mehr Spam als mit Turnstile oder gemeldete echte Besucher, die nicht durchkommen → zurück zu Turnstile.

## 13. Pakete

Bau freigegeben am 07.12.2026, je Stufe eine Abnahme. Die ursprüngliche Aufteilung; Reihenfolge und Stand ab Paket 4 stehen in Abschnitt 15.

| Paket | Inhalt | Stand 23.12.2026 |
|---|---|---|
| 1 | Bibliothek `verification` mit Testvektoren, darunter die Auflösung der Einstellungen (Abschnitt 6) | fertig |
| 2 | Dienst mit API, Raten und Konfiguration je Einbindung | fertig; die Datei-Konfiguration hat die Datenbank mit Verwaltungs-API und MCP abgelöst |
| 3 | IP-Listen: Laden, Prüfen, Zählen | fertig |
| 4 | Widget samt Umstiegsschicht und Browsertests | fertig |
| 5 | Image und Stack, Branch `deploy` | fertig |
| 6 | Anbindung im Formular-Server, mit E2E | über die eigenständige Torwache vorbereitet, nicht gemergt; eingebautes Modul später |

## 14. Entscheidungen

**Beschluss (Lino, 07.12.2026): Die Empfehlungen gelten.** Die Fragen und Alternativen bleiben zum Nachlesen stehen.

1. Reicht der bewusst schwächere Schutz (Abschnitt 1)? **Empfehlung:** ja, als Versuch mit Rückweg, zuerst ein Formular.
2. Verhaltenssignale? **Empfehlung:** nicht bauen, bis es ein konkretes Spamproblem gibt.
3. Umstiegsschicht? **Empfehlung:** ja, schmal wie in Abschnitt 9.
4. IP-Listen: Standardmodus nur zählen oder gleich erschweren? **Empfehlung:** erst zählen; je Einbindung abweichbar (Abschnitt 6).
5. Ausnahmen von „nie abgelehnt“ (Abschnitt 7): kurze Update-Lücke, Verlust der Verbrauchsdatei, Rate je IP. **Empfehlung:** hinnehmen.
   Alternative: bei Ausfall ungeprüft annehmen (keine Ablehnung, aber Spam während der Lücke). **Seit 22.12.2026:** Die Rate je IP lehnt nicht mehr ab, sie erschwert nur. **Seit 20.12.2026:** Die Verbrauchsliste liegt in der Datenbank; die Ausnahme gilt für deren Verlust.
6. Ebene der Einstellungen: je Einbindung (`sitekey`) oder zusätzlich je `action` innerhalb einer Website? **Empfehlung:** nur je Einbindung; wer zwei Formulare einer Website verschieden schützen will, nimmt zwei `sitekey`.
7. Einstellungen in Version 1 nur per Datei und Befehl `show`, oder gleich mit Verwaltungsseite? **Empfehlung:** nur Datei; Seite erst, wenn Erfahrung zeigt, dass sie gebraucht wird. **Ersetzt (Lino, 20.12.2026):** Management-PWA mit API im Eigenbetrieb (Abschnitt 15); Datei und `show` sind entfernt.
8. Dürfen IP-Listen je Einbindung auch **sperren**? **Empfehlung:** nein in Version 1; erst nach Wochen mit Zählerwerten und eigener Entscheidung (Grundsatz „neue Signale zählen zuerst“, Abschnitt 7).
9. Ausnahmeliste eigener Adressen je Einbindung (z. B. Büro) und Sperrliste? **Empfehlung:** Ausnahmeliste ja, Sperrliste nein. Dazu: Quellen und Takt der IP-Listen bleiben Sache des Dienstes; eine Einbindung wählt nur den Modus je Liste, keine eigenen Quellen. **Empfehlung:** so lassen.
10. Schutzgrenzen: Grundlage nicht abschaltbar, Werte nur in festen Bereichen, Abschalten von Mindestalter oder Rate erlaubt mit Warnung und `weakened` in `healthz`? **Empfehlung:** ja. Alternative: Abschalten ganz verbieten.
11. Einstellung wirksam per Neuladen ohne Neustart? **Empfehlung:** ja, mit Rückfall auf die letzte gute Datei. Alternative: nur Neustart, dann mit Update-Lücke. **Ersetzt (20.12.2026):** Änderungen über API und MCP wirken sofort; das Neuladen per Signal ist entfernt.

## 15. Nachtrag: Einbettung und Eigenbetrieb (20.12.2026)

**Vorgabe (Lino, 20.12.2026):** Torwache kommt als eingebautes Modul in eigene Systeme (zuerst das Newsletter-System) **und** läuft
auch ganz eigenständig, mit eigener Datenbank, Branch `deploy`, Management-PWA und API. Das Newsletter-System ist Pilot und erster
Einsatzfall; Kern, Schnittstelle und Statistiken werden zuerst dafür geschnitten, der Eigenbetrieb darf danach kommen.
Das eingebaute Modul im Formular-Server kommt später, der Weg ist offen.

**Ergänzung (Lino, 21.12.2026):** Der eigenständige Betrieb ist vorgezogen, damit auch die Formulare des Formular-Servers die Torwache
nutzen können, und zwar über den laufenden Dienst, ohne auf das Modul zu warten.

### Ein Kern, zwei Betriebsarten

Beide Betriebsarten nutzen **denselben Kern** (Crate `verification`): Aufgabe, Lösung, Token, Einstellungen je Einbindung (Abschnitt 6),
Rate, IP-Listen und Statistik (ADR 20.12. „Schnitt des Kerns“). Es gibt keine zweite Logik; was sich unterscheidet, ist nur, wer speichert und wer anzeigt.

| | Eingebettet (Meilenstein 1: Newsletter) | Eigenständig (Meilenstein 2) |
|---|---|---|
| Wer ruft den Kern auf | das Gastsystem direkt als Rust-Bibliothek | der Dienst `torwache` (Abschnitt 3) |
| Speicher (Verbrauchsliste, Statistik, Einstellungen) | Datenbank des Gastsystems | eigene SQLite-Datei auf dem Volume, eine Instanz |
| Einstellungen und Statistik ansehen und ändern | Oberfläche und MCP des Gastsystems | API, MCP und Management-PWA von Torwache |
| Widget | liefert das Gastsystem unter einer eigenen Route aus (Dateien liegen im Crate) | liefert der Dienst aus (Abschnitt 11) |
| Betrieb | mit dem Gastsystem, kein eigener Container | Image und Stack, Branch `deploy` |

**Schnittstelle:** Das Gastsystem ruft `verification::Guard` direkt auf und bringt Einstellungen, Zeit je Aufruf und einen `Store`
(Token genau einmal verbrauchen, Zahlen ablegen) mit; so bleibt der Kern ohne Netzwerk und ohne eigene Datenbank. Ein Beispiel steht im
README unter „Eingebettet in ein Gastsystem“.

Die Fehlergründe sind dieselben festen Kennungen wie in Abschnitt 3. Die IP-Listen prüft und nutzt der Kern in beiden Betriebsarten gleich
(Abschnitt 5); das Laden aus dem Netz macht der Dienst, die Quellen bleiben Sache des Betreibers.

### Einbettung ins Newsletter-System (gebaut, Pilot)

- **Einschalten:** in den Einstellungen je Kunde mit Hauptschalter, darunter ein Schalter je Eingangsweg. Im Newsletter ist der Schutz
  zunächst **aus**.
- **Drei Wege:** Anmeldeseite unter der Systemadresse, Anmeldeseite unter der eigenen Domain des Kunden, Formulare auf der Website des
  Kunden. Jeder Weg eines Kunden ist eine Einbindung des Kerns.
- **Formulare:** Ist der Weg an, bringt der Einbettcode das Widget selbst mit; bereits eingefügter Code wird einmal neu kopiert.
- **SDK:** Anmeldungen über die PHP-Bibliothek zählen zu den Formularen auf der Website. Der Browser löst die Aufgabe, der Server der
  Website reicht die Antwort weiter. Bei dieser Anbindung bleibt Turnstile als Alternative nutzbar.
- **Stand des Kerns:** Am 23.12.2026 baute der Pilot noch auf einem Kern auf, der eine vielgenutzte Adresse ab 128 Aufgaben in
  5 Minuten abwies (429). Baukarte 1 hebt ihn auf den Stand, der nur noch erschwert (ADR 22.12. „Die Rate bremst“).
- **Technik:** Das Programm bindet das Crate `verification` auf einem festen Git-Stand ein, speichert in seiner eigenen Datenbank und
  liefert das Widget unter `/protection/` selbst aus. Es läuft kein zweiter Dienst.
- **Statistik:** je Weg in derselben Einstellungskarte und per MCP (`signup_protection`, `signup_protection_save`).

### Formular-Backend (über die eigenständige Torwache)

- Der Formular-Server prüft das Token bei einer Turnstile-kompatiblen Adresse (Abschnitt 9): je Formular oder für die ganze Installation
  statt der von Cloudflare. Beides setzt nur der Betreiber (Regel in Abschnitt 10): je Formular direkt in der Datenbank, die
  Verwaltungsoberfläche hat dafür kein Feld. Wird das Formular dort gespeichert, löscht das den von Hand gesetzten Wert, und das
  Formular prüft wieder bei der Vorgabe (ohne eine für die ganze Installation: Cloudflare). Das ist vor dem Umstellen zu beheben.
  Umgestellt werden Adresse und Schlüssel; auf der Seite kommt das Skript dann von Torwache (Abschnitt 12).
- Ohne eigene Adresse bleibt alles wie bisher. Ist die Torwache nicht erreichbar, wird abgelehnt (503), nie ungeprüft angenommen.
- **Stand 23.12.2026:** Es gibt zwei Formular-Server. Im **alten** (PHP) ist die einstellbare Adresse gebaut und lokal gegen das
  Torwache-Image geprüft, noch nicht gemergt und nicht ausgerollt. Der **neue** fragt noch fest bei Cloudflare (Baukarte 3).
- Das eingebaute Modul (Aktivieren in den Einstellungen, automatisch bei den Formularen) kommt später, der Weg ist offen.

### Schalter je Eingangsweg

Ein **Eingangsweg** ist eine Stelle, über die Besucher etwas absenden, beim Newsletter-System zum Beispiel die Anmeldung.
Jeder Eingangsweg ist **eine eigene Einbindung** (eigener `sitekey`, eigene Hosts, Abschnitt 6); dazu kommt je Einbindung der Schalter
`active` (`on`/`off`, Standard des Kerns `on`; ein Gastsystem kann seine Wege zunächst ausgeschaltet anlegen). So ist Torwache je Eingangsweg einzeln ein- und ausschaltbar, und alle Einstellungen aus Abschnitt 6
(Mindestalter, Rate, IP-Listen, Ausnahmen) gelten je Weg, mit Vererbung von den Standardwerten.

| Eingangsweg | Woran erkannt | Was Torwache dort tut |
|---|---|---|
| Formular auf der **Kundendomain** | `Origin` ist eine eingetragene Kundendomain | Widget auf der Kundenseite, volle Prüfung |
| **Direkte System-URL** (Seite des Gastsystems) | `Origin` ist die Adresse des Gastsystems | Widget auf der eigenen Seite, volle Prüfung |
| **SDK im Browser** (Skript auf einer Kundenseite) | `sitekey` der Einbindung (im Newsletter: die der Formulare) | das SDK lädt das Widget, volle Prüfung |
| **SDK oder API vom Server** des Kunden | kein Besucher-Browser, Zugang per API-Schlüssel | nicht möglich: eine Rechenaufgabe ohne Browser schützt nichts; Schutz über den API-Schlüssel des Gastsystems |

- `active = off` heißt ehrlich aus: Das Gastsystem verlangt dort kein Token, die Statistik zeigt den Weg als „aus“. Entscheidung 10
  (Grundlage nicht abschaltbar, `weakened`) gilt für eingeschaltete Wege.
- Nur der Betreiber legt Eingangswege an; eine neue Kundendomain ist ein neuer Host oder eine neue Einbindung, nie eine Angabe aus dem Formular.

### Statistik

Die Statistik ist Teil von Torwache selbst und in beiden Betriebsarten gleich:

- **Zahlen je Einbindung (Eingangsweg):** Aufgaben ausgegeben, gelöst, Prüfungen, bestanden, abgewiesen **je Grund** (feste Kennungen,
  Abschnitt 3), erschwert je Mechanismus und IP-Liste (die heutigen Zähler `_hit`, `_raised`, `_solve_hit`).
- **Verlauf:** Stundenwerte 14 Tage, Tageswerte 13 Monate. Gespeichert im Speicher des Gastsystems bzw. in der eigenen Datenbank; der Dienst
  schreibt alle 10 Sekunden, beim Abfragen und beim Beenden (ADR 20.12. „Statistik mit Verlauf“).
- **Ohne IP und ohne Inhalte:** nur Zahlen. Wer einzelne Anfragen protokolliert, tut das im Gastsystem und übernimmt von Torwache nur
  den Grund; so wird nichts doppelt gezählt.
- **Für Menschen und Agenten gleich:** dieselben Zahlen in der Oberfläche (Gastsystem oder PWA) und per MCP, je Funktion genau ein Weg.
- **Gleiche Kennzahlen wie der Angriffs-Einblick im Formular-Backend (Karte 74ECA104):** „angenommen“ und „abgewiesen“ mit
  Grund. Nutzt das Formular-Backend Torwache, liest der Angriffs-Einblick die abgewiesenen Prüfungen aus dieser Statistik und
  zählt sie nicht selbst; es gibt keine zweite Zählung und keine doppelte Funktion.
- **Aufschlüsselung der Abweisungen (Karte 644B1EBA):** je Website-Hostname, Formular-Kennung und Schritt als Tageszahl,
  ohne IP und Seitenadresse ([docs/rejections.md](docs/rejections.md)).
- **Umgesetzt (Paket 6):** `Guard::statistics` und `Store` im Kern; das Newsletter-System
  zeigt sie je Eingangsweg (Kurz-Konzept „Schutz vor automatischen Anmeldungen“ im Newsletter-Repository).

### Eigenbetrieb: Datenbank, PWA, API

**So läuft die Torwache allein:** ein Container aus dem Image, gestartet mit den Dateien aus dem Branch `deploy` (Compose oder Swarm,
Abschnitt 11), mit eigener SQLite-Datenbank auf dem Volume. Websites laden das Widget vom Dienst, ihr Server prüft das Token beim Dienst.
Verwaltet wird auf einer eigenen, nicht öffentlichen Adresse.

**Externe Domains:** Eine Website-Domain kann per CNAME oder A/AAAA auf die Torwache zeigen. Die Verwaltung nennt den nötigen DNS-Eintrag
und prüft ihn (ADR 22.12. „Externe Domains mit DNS-Prüfung“).

**Regel:** Jede Funktion gibt es für Menschen in der PWA und für Agenten als MCP-Werkzeug, je genau einmal. Ausnahme: Zugänge werden nur
in der PWA verwaltet (Review 00091AE7).

- **Gebaut:** die eigene SQLite-Datenbank für Einstellungen, Verbrauchsliste und Statistik (Abschnitt 2), Verwaltungs-API und MCP (Abschnitt 6).
  Die Startdatei wird einmal übernommen; `check`, `show`, Neuladen per Signal und Verbrauchsdatei sind entfernt (ADRs 20.12. „SQLite“,
  „Übernahme der Konfigurationsdatei“, „Verwaltung über API und MCP“). Der Signaturschlüssel bleibt Docker-Secret;
  geheime Schlüssel, die der Dienst selbst erzeugt, liegen verschlüsselt in der Datenbank (ADR 22.12. „Verwaltungsseite“).
- **Gebaut: Management-PWA** (`frontend/`, in das Programm eingebettet). Entscheidung 7 ist ersetzt: Statt „nur Datei“ gibt es für Menschen eine PWA auf derselben API. Sie zeigt je
  Einbindung Wert, Herkunft, Schalter und Statistik mit Vorschau vor dem Speichern; Anmeldung per Passkey. Tastatur, VoiceOver, hell und
  dunkel gelten (Abschnitt 8). Konzept mit Mockups und Linos
  Entscheidungen (angenommen am 20.12., Review 00091AE7): `docs/admin-pwa/concept.pdf`.
- **Image und Branch `deploy`:** siehe Abschnitt 11.
- Weiter gilt: eine Instanz, kein Deploy und kein neues GHCR-Paket ohne Linos Ja.

### Reihenfolge

Stand 23.12.2026:

1. **Paket 4, fertig:** Widget samt Umstiegsschicht und Browsertests; die Adresse ist einstellbar, damit ein Gastsystem es selbst ausliefern kann.
2. **Paket 5, fertig:** Image und Stack, Branch `deploy`.
3. **Paket 6 (neu), fertig:** Einbettung: Schnittstelle des Kerns mit `Store`, Schalter `active`, Statistik mit Verlauf.
4. **Meilenstein 1, Newsletter-Pilot, gemergt:** Einbau ins Newsletter-System (Einstellungen, Schalter je Eingangsweg, Statistik).
5. **Paket 7 (neu), Meilenstein 2:** Datenbank, API und MCP **fertig**; Management-PWA **fertig** (kein Deploy).
6. **Formular-Server:** über die eigenständige Torwache vorbereitet; eingebautes Modul später, der Weg ist offen.

### Baukarten bis zum Ende (Stand 23.12.2026)

In dieser Reihenfolge. „Fertig“ heißt je Karte: Test zuerst rot, dann grün, CI grün, kein Deploy.

| Nr. | Baukarte | Neue Oberfläche | Fertig, wenn | Stand |
|---|---|---|---|---|
| 1 | **Newsletter: Pilot auf den aktuellen Kern** | nein | 150 Aufgaben von einer Adresse werden alle ausgegeben, die späteren schwerer; Zahlen je Weg unverändert; im Absendeknopf erscheint noch kein Siegel | gebaut, im Newsletter-Repository zum Zusammenführen |
| 2 | **Alter Formular-Server: Anbindung abschließen** | nein | Speichern eines Formulars behält die von Hand gesetzte Prüfadresse; wer nur das Formular bearbeitet, kann sie nicht setzen; Prüfung gegen das Torwache-Image grün; gemergt (ausgerollt wird von Lino) | offen |
| 3 | **Neuer Formular-Server: Prüfadresse einstellbar** | nein | je Formular oder für die Installation, nur durch den Betreiber; ohne Angabe wie bisher Cloudflare; Torwache nicht erreichbar heißt 503 | offen |
| 4 | **Neuer Formular-Server: Angriffs-Einblick liest die Zahlen der Torwache** | nein | für Formulare mit Torwache stammen „abgewiesen“ und Grund aus `/admin/v1/stats`; nichts wird zweimal gezählt | offen, nach 3 |
| 5 | **Newsletter: Siegel im Absendeknopf** | ja, erst als Bild | Lino hat das Bild auf Anmeldeseite und Formular (hell, dunkel, Handy) angenommen, dann eingeschaltet | wartet auf Bild und Ja |

Keine Baukarte, weil noch nicht entschieden: das eingebaute Modul im Formular-Server, die Sperre für ein wiederkehrendes
Netz und CrowdSec (Fallbeispiel unten). Die Seite „Schutz vor Bots“ im Newsletter hat eine eigene Karte (93BCF6BA).

### Fallbeispiel Wiederholungsangriff (Anforderungen, noch nicht entschieden)

Aus einem echten Vorfall im Formular-Backend: zwei Wellen an einem Tag aus demselben Netz, mit rund 200 bis 300 Anfragen je Minute.
Daraus folgt für Torwache und den protokollierenden Server:

| Anforderung | Stand |
|---|---|
| Ein wiederkehrendes Netz erkennen und eine längere Sperre **anbieten** (eine Sperre über 2 Stunden reichte nicht) | offen; Torwache sperrt bisher nie nach IP, sie erschwert nur (ADR 22.12.) und meldet Wellen nur je Einbindung, ohne Adressen (`surge`) |
| Eine Meldung je Angriff (Formular und Netz) mit Beginn, Ende und Anzahl, eine Abschlussmeldung, ein neues Netz sofort eigens | offen; gehört zum Server, der protokolliert und benachrichtigt |
| Die Besucher-IP steht im Ereignis selbst, nicht die des Website-Servers | offen, ebenfalls beim protokollierenden Server |
| Gleiche Kennzahlen wie der Angriffs-Einblick, keine zweite Zählung | festgelegt (oben unter „Statistik“) |
| CrowdSec (Bewertung und Sperrlisten) als Signalquelle prüfen, nie als einzige | offen; in Abschnitt 5 nicht bewertet |
