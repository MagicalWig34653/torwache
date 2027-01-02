# Entscheidungen (kurze ADRs)

## 2026-12-05: Eigenes öffentliches Projekt, nur Konzept
Entscheidung: torwache ist ein eigenes öffentliches Repository ohne Kunden- oder Geheimdaten; Stand ist ein Konzept ohne Code.
Grund: Weiterverwendbar, kein Kundenbezug im Quelltext; Freigabe zum Bauen erst nach Linos Entscheidung.

## 2026-12-05: IP-Listen zuerst nur zählen, nie allein sperren
Entscheidung: Offene Listen (Tor, Spamhaus DROP, Rechenzentren) zählen nur; Erschweren erst nach Wochen und eigener Entscheidung.
Grund: Hinter diesen Adressen sitzen auch echte Menschen; Fehlalarm-Budget null.
Stand seit 07.12.: Der Standardmodus bleibt `zaehlen`; je Einbindung darf `erschweren` gewählt werden (KONZEPT.md Abschnitt 14, Nr. 4).

## 2026-12-06: Einstellungen je Einbindung (Fassung 5)
Entscheidung (Lino, nach dem Lesen von Fassung 4): Erkennungsmechanismen und IP-Listen sind je Einbindung einzeln einstellbar. Stufen: eingebaut, Dienst, Einbindung, je Feld vererbt.
Grund: Linos Wunsch nach dem Lesen von Fassung 4. Gestaltung (Modi aus/zählen/erschweren, Datei statt Oberfläche, kein Sperren durch Listen) war Vorschlag; entschieden am 07.12. (siehe unten, „Empfehlungen aus Abschnitt 14 gelten“).

## 2026-12-07: Bau freigegeben, zuerst Paket 1 (Bibliothek `pruefung`)
Entscheidung (Lino): torwache wird gebaut; löst „nur Konzept“ vom 05.12. ab. Je Stufe eine Abnahme.
Grund: Freigabe nach Fassung 5.

## 2026-12-07: Eine gelöste Aufgabe zählt höchstens einmal
Entscheidung: Das Token trägt den Zufallswert der Aufgabe als Kennung; er bleibt in der Verbrauchsliste, bis kein Token dieser Aufgabe mehr gelten kann.
Grund: Aufgaben werden nicht gespeichert; sonst ergäbe eine Rechnung beliebig viele gültige Tokens.

## 2026-12-07: „Vor dem Start“ misst an der Aufgabe und steht in der Datei
Entscheidung: Ohne lesbare Verbrauchsdatei werden Aufgaben (nicht Tokens) von vor dem Start abgelehnt; die Grenze wird in der Datei mitgeschrieben.
Grund: Sonst gälte ein altes Token nach erneutem Lösen oder nach dem zweiten Neustart wieder.

## 2026-12-07: Zusätzliche Kennungen und volle Liste
Entscheidung: `bad_solution` für eine falsche Rechnung; `unavailable` (503) für nicht beschreibbare Datei **und** volle Liste.
Grund: Das Konzept nennt dafür keine Kennung; eine volle Liste sagt nichts über das Token.

## 2026-12-07: Werte, die das Konzept offen lässt
Entscheidung: Aufgabe gilt 5 Minuten. Bereiche: `fenster_s` 60 bis 3600, `erschweren_ab`/`ablehnen_ab` 1 bis 100000 (ablehnen nicht kleiner als erschweren), `zuschlag_bits` 1 bis 6, `ausnahme_ips` ohne `/0`.
Grund: Feste Bereiche verlangt Abschnitt 6; 3600 folgt aus „IP höchstens eine Stunde“, 6 aus der Obergrenze des Zuschlags.

## 2026-12-07: Empfehlungen aus Abschnitt 14 gelten
Entscheidung (Lino): Alle elf Empfehlungen aus KONZEPT.md Abschnitt 14 sind beschlossen.
Grund: Grundlage für die nächsten Pakete, darunter Neuladen, Schutzgrenzen und Ausnahmeliste.

## 2026-12-07: Nicht geladene IP-Liste einschalten ist ein Startfehler
Entscheidung: Schreibt `[standard]` oder eine Einbindung `zaehlen` oder `erschweren` für eine Liste, die der Dienst nicht lädt, scheitert der Start, auch wenn eine andere Stufe den Wert überdeckt. Ohne Eintrag ist die Liste `aus`.
Grund: KONZEPT.md Abschnitt 6; die Datei darf nichts anderes sagen, als passiert. Löst die frühere Lesart („geerbt heißt aus“) ab.

## 2026-12-15: Dienst auf axum und tokio
Entscheidung: `crates/dienst` nutzt axum/tokio, TLS und Lesefristen bleiben beim vorgeschalteten Proxy.
Grund: Verbreitet und gepflegt; der Dienst steht nach Abschnitt 11 hinter einem Reverse Proxy.

## 2026-12-15: Einzelheiten der API, die das Konzept offen lässt
Entscheidung: `/v1/challenge` verlangt `Origin` (sonst 403 `bad_origin`), unbekannter `sitekey` 400 `bad_sitekey`, unlesbare Anfrage 400 `bad_request` (über 16 KiB: 413), `action` 1 bis 64 Zeichen. `/v1/verify` antwortet bei Ablehnung 200 mit `success: false`, nur `unavailable` mit 503; `issued_at` in Millisekunden. CORS nur für `challenge` und `solve` und nur für eingetragene Hosts.
Grund: Ein Browser braucht CORS, ein Server des Betreibers nicht; feste Kennungen wie in Abschnitt 3.

## 2026-12-15: Rate in festen Fenstern je Einbindung und IP
Entscheidung: Ab der Aufgabe Nummer `erschweren_ab` 2 Bit mehr, ab Nummer `ablehnen_ab` 429; abgelehnte zählen nicht mit. IPv6 zählt je /64. Höchstens 100 000 Absender, weitere werden nicht gezählt. Nur im Speicher, ein Neustart beginnt neu.
Grund: Wenig Speicher, keine IP auf der Platte; im Zweifel nicht ablehnen (Fehlalarm-Budget null).

## 2026-12-15: Betrieb: Umgebung, Secrets, Zähler
Entscheidung: Dienst-Einstellungen (Adressen, Pfade, Proxys) kommen aus `TORWACHE_*`, nicht aus der Konfigurationsdatei. SIGHUP liest Datei und Secrets neu, den Signaturschlüssel nur der Start. Secrets mindestens 16 Zeichen, Schlüssel mindestens 32 Bytes. Zähler auf eigener Adresse (Standard `127.0.0.1:8081`), `X-Forwarded-For` gilt nur von `TORWACHE_PROXYS`.
Grund: Zähler sind so ohne Proxy-Regel nicht öffentlich; die Datei bleibt bei Abschnitt 6.

## 2026-12-15: Fehlalarm-Budget prüft bisher den Dienst, noch keinen Browser
Entscheidung: Die CI spielt den ehrlichen Ablauf gegen den Dienst (20 Besucher hinter einer IP, 15 Minuten, Neustart, Neuladen) mit den Standardwerten und jeder Beispieldatei. Chromium, Firefox und WebKit folgen mit dem Widget (Paket 4).
Grund: Ohne Widget gibt es im Browser nichts zu prüfen.

## 2026-12-20: IP-Listen: Quellen aus der Umgebung, Kopie auf dem Volume
Entscheidung: Alle drei Listen werden ohne weitere Angabe von den Adressen aus KONZEPT.md Abschnitt 5 geladen; `TORWACHE_LIST_*` ersetzt die Adresse oder schaltet mit `off` ab. Nur `https`, `http` nur für den eigenen Rechner, keine Weiterleitungen, höchstens 10 MiB je Datei. Abruf mit `ureq` in einem eigenen Faden, nach Fehlern eine Stunde später. Die Dateien liegen wie geladen in `TORWACHE_LIST_DIR` (Spamhaus: ©-Zeile und Datum bleiben dabei).
Grund: Wie beim Betrieb üblich (15.12.) stehen Dienst-Einstellungen in `TORWACHE_*`; Standard ist laut Abschnitt 6 „zählen“, das geht nur mit geladenen Listen.

## 2026-12-20: IP-Listen: Prüfschwellen
Entscheidung: Mindestens 200 (Tor), 500 (Spamhaus), 5000 (Rechenzentren) Einträge; jede Datei einer Liste braucht Einträge. Ist die bisherige Fassung älter als 7 Tage, gilt die Grenze „Größe höchstens um die Hälfte geändert“ nicht mehr.
Grund: Zahlen lässt das Konzept offen (Stand heute: 1 351, 1 854, 54 761). Ohne die Ausnahme bliebe eine Liste nach einem echten Sprung für immer stehen.

## 2026-12-20: IP-Listen: Zahlen und `healthz`
Entscheidung: Zähler je Einbindung `<liste>_hit`, `<liste>_raised`, `<liste>_solve_hit` (`tor`, `spamhaus_drop`, `datacenter`); Stand, Alter und Einträge je Liste in `healthz` unter `ip_lists`, dieser Einbindungsname ist darum gesperrt.
Grund: Abschnitt 5 verlangt Aufgaben und Lösungen je Liste und das Alter; neue Namen sind englisch.

## 2026-12-20: Ein Name je Liste, Zähler einheitlich
Entscheidung: Die Listen heißen überall wie in der Konfigurationsdatei (`tor`, `spamhaus_drop`, `rechenzentren`): Zähler, `healthz` (unter `ip_listen`), `TORWACHE_LIST_*`, Log, Ablage. Alle Zählernamen enden auf `_hit`, `_raised`, `_solve_hit`; `automation_treffer`, `automation_erschwert`, `rate_erschwert` heißen jetzt `automation_hit`, `automation_raised`, `rate_raised`. Ersetzt die Namen aus dem Eintrag „IP-Listen: Zahlen und `healthz`“.
Grund: Befund der Abnahme; noch liest niemand die alten Namen (kein Image, kein Deploy).
Überholt am 20.12. (nächste Einträge): `rechenzentren` und `ip_listen` heißen `datacenter` und `ip_lists`; „ein Name je Liste“ gilt weiter.

## 2026-12-20: Alle Namen englisch, deutsche Konzeptnamen überholt
Entscheidung (Regel „Code nur Englisch“, Lino 18.12.): Konfiguration, Umgebung, Befehle, API, Zähler, Dateien, Module und Testvektoren heißen englisch. Alle deutschen Namen in früheren Einträgen sind überholt; es gibt keine Alt-Namen als zweiten Weg (kein Image, kein Release, kein Deploy).
`[standard]` → `[defaults]`, `[einbindung.x]` → `[integration.x]`, `secret_datei` → `secret_file`, `mindestalter.sekunden` → `min_age.seconds`, `modus` → `mode` (`an`/`aus` → `on`/`off`, `zaehlen`/`erschweren` → `count`/`raise`), `fenster_s` → `window_s`, `erschweren_ab` → `raise_at`, `ablehnen_ab` → `reject_at`, `zuschlag_bits` → `extra_bits`, `ip_listen.rechenzentren` → `ip_lists.datacenter`, `ausnahme_ips` → `exempt_ips`.
`TORWACHE_{KONFIG,SCHLUESSEL_DATEI,VERBRAUCH_DATEI,ADRESSE,ZAEHLER_ADRESSE,PROXYS,LIST_RECHENZENTREN}` → `TORWACHE_{CONFIG,KEY_FILE,USED_FILE,ADDRESS,COUNTERS_ADDRESS,PROXIES,LIST_DATACENTER}`; Standardpfade `torwache_key`, `/var/lib/torwache/used`.
`pruefe`/`zeige` → `check`/`show`, `/zaehler` → `/counters`, `abweichend` → `weakened`, Crates `pruefung`/`dienst` → `verification`/`service`, `beispiel/` → `example/`, `testvektoren/` → `testvectors/`. Signatur läuft über `challenge.` statt `aufgabe.`, Verbrauchsdatei beginnt mit `torwache-used 1`.
Grund: Vor dem ersten Release, damit keine deutschen Namen veröffentlicht werden.

## 2026-12-20: Ausgaben des Programms englisch
Entscheidung: Log, Fehlertexte, Hilfe und die Tabelle von `show` sind englisch. Deutsch bleiben Doku und später die Texte für Besucher.
Grund: Konfigurationsfehler stehen im Log; eine Sprache für das ganze Programm.

## 2026-12-20: Einbettung und Eigenbetrieb (Nachtrag, KONZEPT.md Abschnitt 15)
Entscheidung (Lino, 20.12. 15:51, 15:55, 16:02, 16:08): Ein Kern für zwei Betriebsarten: eingebettet als Rust-Bibliothek (zuerst im Newsletter-System, Pilot und erster Einsatzfall) und eigenständig mit eigener Datenbank, Branch `deploy`, Management-PWA, API und MCP. Schalter und Statistik je Eingangsweg, in beiden Betriebsarten gleich. Der Einbau in den Formular-Server ruht: später, Weg offen. Torwache hat Priorität direkt hinter dem Newsletter.
Grund: Linos Vorgaben vom 20.12.

## 2026-12-20: Entscheidung 7 (nur Datei) ersetzt durch die Management-PWA
Entscheidung (Lino, 20.12. 16:08): Im Eigenbetrieb gibt es eine Management-PWA (Anmeldung per Passkey) mit API und MCP statt „nur Datei“. Ihre Oberfläche geht vor dem Bau als Review an Lino.
Grund: Linos Vorgabe; löst die Empfehlung 7 aus KONZEPT.md Abschnitt 14 ab.

## 2026-12-20: Eingangsweg ist eine Einbindung, dazu `active`
Entscheidung: Jeder Eingangsweg (Kundendomain, direkte System-URL, SDK im Browser) ist eine eigene Einbindung mit eigenem `sitekey`; neu ist nur der Schalter `active` (`on`/`off`, Standard `on`). Für Aufrufe vom Server ohne Besucher-Browser gibt es keine Torwache-Prüfung.
Grund: Abschnitt 6 hat Einstellungen und Vererbung je Einbindung schon; ein eigenes Konzept „Eingangsweg“ wäre eine zweite Lösung. Eine Rechenaufgabe ohne Browser schützt nichts.

## 2026-12-20: Datenbank ersetzt die Dateien, kein zweiter Weg
Entscheidung (Vorschlag, gilt ab Paket 7): Im Eigenbetrieb liegen Einstellungen, Verbrauchsliste und Statistik in einer eigenen Datenbank (Vorschlag SQLite, eine Instanz). Die Konfigurationsdatei wird einmal übernommen und dann samt `check` und Neuladen per Signal entfernt. Eingebettet speichert das Gastsystem über eine Speicher-Schnittstelle des Kerns. Bis Paket 7 gilt Abschnitt 2 („keine Datenbank“).
Grund: Lino will eine eigene Datenbank; Datei und Datenbank nebeneinander wären zwei Wege zum Ändern.

## 2026-12-20: Neue Reihenfolge der Pakete
Entscheidung: 4 Widget (Adresse einstellbar für Gastsysteme), 5 Image und Stack mit Branch `deploy`, 6 Einbettung (Schnittstelle, Speicher, `active`, Statistik mit Verlauf), dann Newsletter-Pilot (Meilenstein 1, eigenes Konzept mit Review an Lino), 7 Eigenbetrieb mit Datenbank, PWA, API, MCP (Meilenstein 2). Das frühere Paket 6 (Formular-Server) ruht.
Grund: Lino 16:08 nennt 4 und 5 als nächste Schritte; 16:02 schneidet Kern, Schnittstelle und Statistik zuerst für den Newsletter.

## 2026-12-20: Ein Widget für Dienst und Gastsystem
Entscheidung: Das Crate `verification` enthält das Skript inklusive Worker als `WIDGET`. Die API liegt am Skripthost unter `/v1/`, am Skript überschreibbar per `data-api-base`. Die Aufgabe gibt zusätzlich `min_age_ms` zurück.
Grund: Das Gastsystem kann dieselbe Datei unter eigener Adresse ausliefern. Ein Blob-Worker funktioniert auch bei getrennten Hosts. Der Browser wartet die konfigurierte Mindestzeit ab, ohne signierte Daten selbst zu lesen.

## 2026-12-20: Umstieg und Aktion
Entscheidung: `siteverify` nimmt JSON und beide üblichen Formularformate an. Es gibt die signierte Aktion zurück. Der Formularserver vergleicht Host und Aktion. Ohne angegebene Aktion nutzt das Widget `default`. Bei `/v1/verify` bleibt die erwartete Aktion Pflicht.
Grund: Abschnitt 9 kennt bei der Prüfung nur Secret und Antwort. Beide Wege verwenden dieselbe Tokenprüfung und Verbrauchsliste.

## 2026-12-20: Beginn und Erneuerung
Entscheidung nach Kartenvorgabe vom 13.12.: Beim Öffnen des Formulars löst das Widget sofort, auch vor der ersten Eingabe. Das präzisiert den Startzeitpunkt aus Abschnitt 8 und ersetzt die bisherige Entscheidung. Mit `execution: "execute"` startet es erst auf Abruf. Nach vier Minuten leert es das Feld und meldet den Ablauf. Nur bei begonnenem Formular im sichtbaren Tab erneuert es das Token automatisch (Abschnitt 7).
Grund: Beim normalen Ausfüllen ist die Prüfung bis zum Absenden fertig. Unberührte Formulare erzeugen keine laufenden Anfragen.

## 2026-12-20: Frühes Absenden ohne Seitenskript
Entscheidung: Im automatischen Modus hält das Widget die Übermittlung ohne Token an. Es meldet, dass noch nichts gesendet wurde, und bittet nach der Prüfung um erneutes Absenden.
Grund: Auch ohne Callback ist der nächste Schritt klar. Ein bewusstes zweites Absenden verhindert, dass die Seite später geänderte Daten ungefragt oder doppelt übermittelt.

## 2026-12-20: Ein Stack für Compose und Swarm
Entscheidung: Eine Stack-Datei mit dateibasierten Secrets und einer Konfiguration. Der Healthcheck gehört zum Image. Kein veröffentlichter Port, eine Instanz auf einem markierten Swarm-Knoten, lokale Daten auf einem Volume.
Grund: Beide Betriebsarten prüfen denselben Dienst. Die Verbrauchsliste darf beim Update weder parallel beschrieben werden noch auf einem anderen Knoten fehlen.

## 2026-12-20: Lokaler Start ohne externe Abfragen
Entscheidung: Das Startbeispiel nutzt ein lokal gebautes Image und schaltet die drei Listenquellen ausdrücklich aus. Der Dienst selbst behält seine Standardquellen.
Grund: Der erste Start braucht weder ein veröffentlichtes Paket noch ausgehende Verbindungen zu Listendiensten.

## 2026-12-20: Schnitt des Kerns (`Guard` und `Store`)
Entscheidung: `verification::Guard` enthält den ganzen Ablauf samt Rate, IP-Listen und Zählern; Dienst und Gastsystem rufen denselben Code. Das Gastsystem gibt nur einen `Store` mit (Token genau einmal verbrauchen) und die Zeit je Aufruf; ein eigener Uhr-Trait entfällt. Das Laden der Listen aus dem Netz bleibt im Dienst, der Kern prüft und nutzt sie.
Grund: KONZEPT.md Abschnitt 15; die Zeit je Aufruf gab es schon, ein zweiter Weg dafür bringt nichts.

## 2026-12-20: Ausgeschaltete Einbindung (`active = off`)
Entscheidung: Aufgabe und Lösung laufen weiter, ohne Rate, Mindestalter und Zuschläge. Die Prüfung antwortet für ihr Secret auch ohne Token mit Erfolg und zählt `unchecked`; `healthz` zeigt `off`. Teilen sich mehrere Einbindungen ein Secret, gilt das ohne Token nur, wenn alle aus sind.
Grund: KONZEPT.md Abschnitt 15 („dort wird kein Token verlangt“): Der Server des Betreibers kennt den Schalter nicht, und kein Besucher darf an einem ausgeschalteten Weg hängen bleiben.

## 2026-12-20: SQLite für den Eigenbetrieb
Entscheidung: `rusqlite` mit eingebautem SQLite, eine Datei (`TORWACHE_DB_FILE`), WAL und `synchronous=FULL`; die Verbrauchsdatei entfällt. Eine neue Datenbank lehnt Aufgaben von vor ihrem Anlegen ab. Eine beschädigte Datenbank stoppt den Start, sie wird nicht still ersetzt.
Grund: Ein Token muss vor der Antwort auf der Platte sein; wer still neu anfängt, vergisst Einbindungen und Verbrauchtes. Ersetzt die Dateiregeln vom 07.12. für den Dienst.

## 2026-12-20: Übernahme der Konfigurationsdatei, Secrets bleiben Dateien
Entscheidung: Nur eine neue Datenbank liest `TORWACHE_CONFIG`, streng geprüft und in einem Schritt. `check`, `show`, das Neuladen per `SIGHUP` und `/counters` sind entfernt. Je Einbindung bleibt `secret_file`; fehlt die Datei beim Start, ist nur diese Einbindung außer Betrieb (`secret_missing`), beim Ändern über API oder MCP ist sie ein Fehler.
Grund: KONZEPT.md Abschnitt 15 (kein zweiter Weg, Docker-Secrets). Den Betreiber darf eine fehlende Datei nicht aussperren.

## 2026-12-20: Verwaltung über API und MCP
Entscheidung: Eigene Adresse, Zugang nur mit Admin-Token aus einer Datei (mindestens 32 Zeichen), ohne Datei ist die Verwaltung aus. API und MCP rufen dieselben Vorgänge (`manage.rs`); Ändern ist JSON Merge Patch mit `dry_run` als Vorschau. MCP ohne Sitzungen; Anfragen mit `Origin` werden abgelehnt.
Grund: Ein Token reicht bis zur PWA mit Passkey (eigenes Konzept); Merge Patch bildet „geerbt“ als fehlenden Wert ab.

## 2026-12-20: Statistik mit Verlauf
Entscheidung: Der Kern zählt im Speicher je Einbindung, Name und Stunde; der Dienst schreibt alle 10 Sekunden, beim Abfragen und beim Beenden. Nach Stunden 14 Tage, nach Tagen 396 Tage. Zahlen gelöschter Einbindungen bleiben bis zum Ablauf.
Grund: KONZEPT.md Abschnitt 15; ein Schreibzugriff je Aufgabe wäre unnötig. Bei einem harten Abbruch fehlen höchstens zehn Sekunden Zahlen, nie verbrauchte Tokens.

## 2026-12-20: Paket nach GHCR nur auf Knopfdruck
Entscheidung: Lino hat das öffentliche Paket `ghcr.io/magicalwig34653/torwache` freigegeben (amd64 und arm64, `:<kurzer sha>` und `:latest`). `publish.yml` wird von Hand auf `main` gestartet, baut und prüft je Architektur und schiebt genau diese Images als ein Manifest hoch; kein Push bei jedem Merge. Das Startbeispiel bleibt beim lokalen Tag `torwache:local`.
Grund: Der Mac baut kein amd64, die CI beide nativ samt Smoke. `:latest` soll sich nicht unbemerkt ändern.

## 2026-12-20: Abnahme f-b554a456: Sitekey aus dem Namen, Warnung bei liegengebliebener Datei
Entscheidung: Eine neue Einbindung ohne `sitekey` bekommt `sk_<name>_<8 Hex>`, die Hex-Zeichen aus SHA-256 des Namens; die Vorschau (`dry_run`) zeigt damit denselben Schlüssel wie das Speichern. Liegt `TORWACHE_CONFIG` bei einer vorhandenen Datenbank noch da, meldet der Dienst bei jedem Start eine Warnung, dass sie nicht gelesen wird. Die Datenbankdatei entsteht mit Rechten 600. Eine nicht geladene IP-Liste hat als Herkunft `built_in`, nicht `defaults`.
Grund: Befunde 1 bis 3 und 5 der Abnahme. Ein Sitekey ist öffentlich, er muss nicht zufällig sein; wer eine Einbindung löscht und neu anlegt, behält den Schlüssel. Die Datei selbst zu entfernen ist Sache des Betreibers (Config-Mount ist nur lesbar); `deploy` behält sie, weil ein neuer Start sie braucht.

## 2026-12-20: Statistik mit Verlauf im Kern (Paket 6)
Entscheidung: Zählen, Stunden- und Tageswerte, Aufbewahrung (14 Tage, 13 Monate) und Summen (`passed`, `rejected`, `totals`, `series`) liegen im Kern (`Guard::statistics`, `Guard::prune`). Der `Store` hält nur Zeilen (`add`, `counts`, `forget_counts`). Eine Prüfung ohne lesbares Token zählt für die Einbindung, deren Secret sie nennt, wenn es genau eine ist. `secret_file` ist im Kern optional und nur im Dienst Pflicht.
Grund: Dienst und Gastsystem zeigen dieselben Zahlen ohne zweite Rechnung; Bots senden oft gar kein Token und sollen trotzdem beim Eingangsweg als abgewiesen erscheinen. Ein Gastsystem hält Secrets in der eigenen Datenbank.

## 2026-12-20: Gleiche Kennzahlen wie der Angriffs-Einblick (Abnahme f-bd5ad120)

Torwache zählt „angenommen“ und „abgewiesen“ mit Grund; der Angriffs-Einblick im Formular-Backend (Karte 74ECA104) liest die
abgewiesenen Prüfungen daraus, sobald das Formular-Backend Torwache nutzt, und zählt sie nicht selbst. Verweis in
KONZEPT.md Abschnitt 15, „Statistik“.

## 2026-12-20: Betriebsdateien aus main und Hostwechsel nach dem Start
Entscheidung: Ein Export speist Tests und Branch `deploy`. Der Workflow hängt bei geändertem Inhalt einen Commit an den bisherigen Stand an. `set-host.sh` ruft für die Beispielwebsite die vorhandene MCP-Verwaltung im Container auf.
Grund: Server können per Fast-Forward aktualisieren. Die Startdatei wird nur einmal importiert und Swarm erlaubt keine nachträgliche Änderung einer Config.

## 2026-12-21: Swarm-Test in der CI, Browser-Durchlauf gegen das Image nur als Einzelnachweis
Entscheidung: `tests/swarm.sh` läuft im Container-Job auf amd64 und arm64 (native Runner), nicht mehr nur von Hand. Der Durchlauf mit echten Browsern gegen das Image (Beispielseite, Ausfall, Neustart) wird bei Bedarf auf einem Wegwerf-Branch gestartet und nicht gemergt; die Browser-Tests gegen das lokal gebaute Programm bleiben der Dauerlauf.
Grund: Der Swarm-Stack ist ein eigener Weg ins Produktivsystem (Entscheidung vom 20.12.) und gehört wie der Compose-Stack zu jedem Lauf. Ein Browser-Durchlauf je Merge kostet CI-Zeit und prüft nichts, was die Dauertests nicht schon abdecken; das Image selbst prüft der Container-Job.

## 2026-12-21: Image folgt `main`, Meldung zur liegengebliebenen Startdatei (Abnahme f-6aea8078, S13/H1/M1)
Entscheidung: `:latest` im Paket `ghcr.io/magicalwig34653/torwache` wird nach jeder Änderung am Dienst oder Widget mit dem vorhandenen `publish.yml` (Handstart auf `main`) neu gebaut; kein neues Paket, kein Deploy. Die Meldung beim Start mit vorhandener Datenbank sagt jetzt, dass die Startdatei unverändert bleiben kann, wie die Anleitung.
Grund: Die Anleitung auf `deploy` nennt `:latest` und verlinkt das README von `main`; beide müssen denselben Stand beschreiben. Wer der alten Meldung folgte, änderte `stack.yml` und bekam beim Update einen Konflikt.

## 2026-12-21: Hosts und Sitekey werden beim Speichern streng geprüft
Entscheidung: `hosts` müssen echte Hostnamen sein (Labels aus Buchstaben, Ziffern und `-`, durch einzelne Punkte getrennt; kein Schema, Port, Pfad, Platzhalter oder Schlusspunkt), ein `sitekey` besteht nur aus `A-Za-z0-9_-`. Die Prüfung steht in `settings.rs` und gilt damit für API, MCP und Import der Startdatei gleich; die Fehlermeldung nennt den Wert und ein Beispiel. Hosts werden klein geschrieben gespeichert (API, MCP und Import der Startdatei, auch in den Standardwerten); beim Auflösen wird zusätzlich klein gelesen, damit auch ältere Zeilen und die Bibliothek ohne Datenbank gleich wirken. Nachtrag nach Abnahme f-14130977 (zuerst nur beim Auflösen klein, dann API und Datenbank zeigten zwei Schreibweisen). Über API und MCP nennt die Fehlermeldung den Ort als `integration "shop"` statt `[integration.shop]`; Dateimeldungen beim Start behalten die TOML-Schreibweise. Platzhalter wie `*.example.org` gibt es nicht, jede Adresse wird einzeln eingetragen; IPv6-Adressen als Host gehen nicht.
Grund: Ein falscher Eintrag wurde gespeichert, `healthz` meldete `ok`, und jede Aufgabe endete mit 403 `bad_origin`. Der Betreiber sollte den Fehler beim Speichern sehen, nicht an den Besuchern.

## 2026-12-21: Warnung bei `X-Forwarded-For` von einem nicht eingetragenen Proxy
Entscheidung: Kommt `X-Forwarded-For` von einer Verbindung, die nicht in `TORWACHE_PROXIES` steht, schreibt der Dienst höchstens einmal pro Stunde (ein Zeitgeber für den ganzen Dienst, im Speicher) eine Warnung ins Log. Sie nennt die Adresse der Verbindung nur, wenn sie aus dem eigenen Netz kommt (privat, Loopback, link-local, ULA); bei einer öffentlichen Adresse steht „a public address“, den Header-Inhalt nennt sie nie. Der Header bleibt wie bisher ohne Wirkung.
Grund: Hinter einem Proxy ohne Eintrag teilen sich alle Besucher eine Rate, die Standardwerte drosseln dann die ganze Website (Fehlalarm), und im Log stand nichts. Wird der Dienst direkt erreicht, ist die Verbindungsadresse ein Besucher; Besucheradressen kommen nicht ins Log.

## 2026-12-21: Das Widget-Skript ist eine Stunde cachebar
Entscheidung: `/turnstile/v0/api.js` kommt mit `Cache-Control: public, max-age=3600` und einem `ETag` (SHA-256 des Inhalts, gekürzt); `If-None-Match` ergibt `304`. `no_store` setzt `no-store` nur, wo eine Route noch keinen `Cache-Control` gesetzt hat. Alle anderen Wege (auch Verwaltung) bleiben `no-store`.
Grund: Jeder Seitenaufruf lud das Skript neu, auf schwachen Handys spürbar. Eine Stunde ist die Verzögerung, mit der eine neue Fassung bei Besuchern ankommt; wer das Skript selbst ausliefert (Gastsystem), entscheidet über seine eigenen Header.

## 2026-12-21: Ein Zustand je Einbindung, ein Listen-Stand, eine Werkzeugtabelle (Entflechten, Lösung 2)
Entscheidung: `Integration::state(secret_missing)` im Kern ist die einzige Stelle, die `ok`, `weakened`, `off` und `secret_missing` bestimmt (Vorrang: fehlendes Secret vor `off` vor `weakened`); `Guard::health` bekommt dafür von der Gastseite, welche Einbindung ihr Secret nicht lesen kann. `Service::list_states` baut den Stand der IP-Listen als JSON, `healthz` und die Übersicht zeigen dieselben Felder. MCP hat eine Tabelle `TOOLS` (Name, Beschreibung, Schema, Ausführung); ein Name, der nicht darin steht, ist ein Fehler (-32602), kein Aufruf der Statistik.
Grund: Ein neuer Zustand oder ein neues Werkzeug soll an einer Stelle geändert werden. Das sichtbare Verhalten bleibt gleich (Tests `state.rs`, `ip_lists.rs`). `Guard::warnings` bleibt: es sagt, welcher Teil abgeschaltet ist, nicht den Zustand.

## 2026-12-21: Vorschau nur mit dem genauen Parameter (Karte 505FC689)

Entscheidung: `PATCH` nimmt nur `dry_run=true|false`, `DELETE` gar keinen Parameter; alles andere ergibt 400 und ändert nichts.
Grund: Ein vertippter Vorschau-Wunsch hat vorher gespeichert oder gelöscht. MCP prüft das schon (`deny_unknown_fields`).

## 2026-12-21: Gespeicherte falsche Hosts verhindern den Start nicht (Karte F8DC9539)

Entscheidung: Die Formprüfung für `hosts` und `sitekey` gilt beim Ändern (nur für die geänderte Einbindung bzw. die Standardwerte) und beim Import der Startdatei. Für schon gespeicherte Zeilen gibt es beim Start nur eine Warnung mit Ort und Wert. Die Bibliothek prüft weiter streng (`resolve_all`); der Dienst nutzt `resolve_all_with`.
Grund: v0.3.0 hat jeden Wert gespeichert; das Update darf nicht am Start scheitern, sonst ist auch die Verwaltung zum Reparieren weg.

## 2026-12-21: Nach „Zurück“ neues Token (Karte 70004CE7)

Entscheidung: Bei `pageshow` mit `persisted` macht das Widget ein `reset` und ruft, wenn ein Token im Feld stand, `expired-callback` auf.
Grund: Die Seite aus dem Vor-/Zurück-Speicher hält das verbrauchte Token (in Chromium nachgestellt); die Gastseite muss erfahren, dass es nicht mehr gilt. Der Browsertest startet dafür ein eigenes Chromium mit eingeschaltetem Speicher, weil Playwright ihn abschaltet.

## 2026-12-21: Gespeicherter falscher Host oder Sitekey zeigt `restricted` (Karte 2484F177)

Entscheidung: `Integration::state(secret_missing, wrong_value)` kennt einen fünften Zustand `restricted` (Vorrang: fehlendes Secret vor `off` vor `restricted` vor `weakened`); es ist weiter die einzige Stelle. Der Dienst merkt sich beim Bauen der Einstellungen, welche Einbindung einen früher gespeicherten Wert falscher Form hat (ein falscher Host in den Standardwerten trifft jede Einbindung ohne eigene `hosts`). `healthz` zeigt den Zustand, die Übersicht (API und MCP, gleiche Funktion) zusätzlich `problem` mit deutschem Klartext: welcher Wert, wie beheben. Start wird nicht verweigert (Entscheidung F8DC9539).
Grund: Bisher stand die Warnung nur einmal im Log; `healthz` sagte `ok`, Besucher bekamen still `bad_origin`. `healthz` bleibt ohne Werte (öffentlich), der Klartext steht nur in der Verwaltung.

## 2026-12-21: Status je Widget und gemeinsame Live-Region

Entscheidung: `data-status` bzw. die Render-Option `status` steuert die normale Fortschritts- und Abschlussmeldung.
`visible` bleibt Standard, `hide-complete` blendet den Abschluss optisch aus, `screen-reader` beide Meldungen.
Die vorhandene Live-Region bekommt die Klasse `torwache-status` und `data-state`. Hinweise zu Ausfall und
erneutem Absenden bleiben sichtbar. Das Newsletter-Beispiel verwendet dieselbe Einbindung.
Grund: Besucher müssen auch nach einem frühen Absenden wissen, ob die Nachricht angekommen ist.
Eine Einstellung zur Darstellung gehört zur Seite und ändert weder die Prüfung noch die Serverkonfiguration.

## 2026-12-21: Lokaler Vergleich mit getrennten CPU-Messungen

Entscheidung: `npm run check:local` verwendet die vorhandene Newsletter-Testseite und das
Testprogramm des Dienstes im Release-Build. Je Profil werden drei Messungen pro Fall mit
Einzelwerten und Median ausgegeben. Die Zeit im Browser wird getrennt von der CPU-Zeit
einzelner Dienstentscheidungen berichtet. Rate und synthetische Listen prüft der Dienst
im Prozess mit kontrollierter Uhr. Für die CPU-Uhr nutzt nur der Test die bereits im
Abhängigkeitsbaum enthaltene Bibliothek `rustix`.
Grund: Eine lokale Prüfung der Grenzen braucht weder fremde Adressen als Netzwerkziele
noch Last auf dem Server. Die Kosten einer einzelnen Tokenprüfung und die einer
Browser-Anmeldung beantworten unterschiedliche Fragen.

## 2026-12-21: Bot-Klassen als Test gegen das eigene Programm

Entscheidung: `crates/service/tests/bot_classes.rs` startet das echte Programm auf Loopback und schickt je Bot-Klasse
vollständige Anmeldungen durch HTTP. `npm run check:local` führt ihn im Release-Build mit und zeigt ihn im selben
Bericht. Das Ziel ist fest der selbst gestartete Prozess. Besucheradressen gibt es nur als `X-Forwarded-For`
eines lokalen Proxys, Listen nur mit erfundenen Einträgen. Der Test hält auch Schwächen fest, darunter
abgewiesene Besucher am Anschluss eines Massenversenders. Wer das ändert, passt die Erwartung bewusst an.
Grund: Der Betreiber soll selbst sehen, was der Schutz leistet, ohne dass ein Werkzeug gegen fremde Seiten entsteht.

## 2026-12-21: Vorarbeit zur Verwaltungs-PWA (Branch `torwache/prework-verwaltung`, Linos Ja: Review 00091AE7)
Bestand in main vor dieser Arbeit: Statistik mit Verlauf im Kern, Datenbank, Übernahme der Konfigurationsdatei, Verwaltung über API und MCP mit Admin-Token. Neu und konzeptunabhängig: die folgenden vier Einträge. Die Oberfläche selbst bleibt dem Konzept vorbehalten.

## 2026-12-21: Feste Kennungen mit deutschem Text im Kern
Entscheidung: `verification::NAMES` hält zu jedem gezählten Namen Kennung, Art (`step`, `passed`, `rejected`, `signal`) und deutschen Text (`text_de`); `Guard::statistics` liefert `names` für alle vorkommenden Namen mit. Ein Test liest `guard.rs` und scheitert an jedem gezählten Namen ohne Eintrag.
Grund: Wer Zahlen zeigt (PWA, Newsletter-System, Angriffs-Einblick), soll keine Kennung übersetzen müssen und keine zweite Liste führen; Kennungen bleiben für API und MCP englisch, der Text ist Nutzertext.

## 2026-12-21: Änderungsverlauf in der Datenbank
Entscheidung: Jede gespeicherte Änderung (auch die Übernahme der Datei) schreibt in derselben Transaktion eine Zeile (`changes`: Zeit, Wer, Weg `api`/`mcp`/`import`, Abschnitt, vorher, nachher). `GET /admin/v1/changes` und `list_changes` zeigen sie neueste zuerst mit den geänderten Feldern von → nach (`null` heißt geerbt). 396 Tage, wie die Tageswerte. Datenbank-Layout 2 (Umstieg aus 1 beim Start). Kein „Rückgängig“ in dieser Stufe.
Grund: Die PWA braucht „wer hat was geändert“; ohne zweite Quelle für API und MCP. Vorher und nachher stehen so da, wie sie geschrieben wurden (nur Pfade von Dateien, nie Secrets).

## 2026-12-21: Passkey-Anmeldung, Sitzungen und Einrichtungslink
Entscheidung: `TORWACHE_ADMIN_ORIGIN` (https, für Versuche `http://localhost`) schaltet die Anmeldung ein; Relying-Party-ID ist dessen Host. Nur ES256, Nutzerprüfung verlangt, Attestation `none`, auffindbare Passkeys; Prüfung mit `p256` und `ciborium` im Dienst, kein fertiges WebAuthn-Paket (zieht OpenSSL, das Image ist musl). Den ersten Einrichtungslink schreibt der Dienst beim Start ins Log, solange niemand einen Passkey hat (15 Minuten, einmal); weitere macht eine angemeldete Person (Nachbesserung 2026-12-22). Sitzung: Cookie `HttpOnly`, `SameSite=Strict`, `Path=/admin`, bei https `Secure`; in der Datenbank nur als Digest; 8 Stunden Leerlauf, 7 Tage höchstens. Schreibende Anfragen mit Sitzung brauchen `Origin` gleich der Verwaltungsseite. MCP bleibt beim Token (Entscheidung vom 20.12.: MCP ohne Sitzungen). Jede Anmeldung scheitert mit derselben Meldung; Zähler eines Passkeys muss wachsen (außer er meldet immer 0). Datenbank-Layout 3.
Grund: KONZEPT.md Abschnitt 15 (Anmeldung per Passkey); das Token bleibt der Weg für Agenten, aber nicht für Zugänge. Ein Passkey-Zähler schützt vor kopierten Passkeys, `Origin` vor Formularen fremder Seiten, die das Cookie mitschicken.

## 2026-12-21: Eine Quelle für alle Wege der Verwaltung
Entscheidung: Einbindungen, Vorgaben, Verlauf und Statistik gibt es je einmal in `manage.rs`; API (Token oder Sitzung) und MCP (Token) rufen dieselben Funktionen, der Verlauf nennt den Weg und, bei Sitzungen, den Passkey (`passkey:<Name>`). **Ausnahme Zugänge: siehe Nachbesserung 2026-12-22; dort steht auch, was an der ersten Fassung falsch war.**
Grund: Linos Regel „jede Funktion einmal in der Oberfläche und per MCP“; keine zweite Rechnung.

## 2026-12-20: Verwaltungs-PWA, Entwurf 1
Entscheidung (angenommen, Review 00091AE7): Vier Bereiche (Übersicht mit Eingangswegen, Standardwerte, IP-Listen, Zugänge), Eingangsweg als Unterseite. SvelteKit mit shadcn-svelte, vom Dienst ausgeliefert. Jede Funktion genau einmal in der PWA und genau ein MCP-Werkzeug; Zugänge nur in der PWA (Frage 4). Vier Ja/Nein-Fragen in `docs/admin-pwa/concept.pdf`.
Grund: Abschnitt 15 verlangt das Review der Oberfläche vor dem Bau; der Schalter „Aktiv“ und die Liste der Eingangswege stehen je nur an einer Stelle, damit nichts doppelt ist.

## 2026-12-20: Verwaltungs-PWA: vier Fragen entschieden
Entscheidung (Lino, Review 00091AE7, 20.12. 22:38): Passwort-Anmeldung als Schalter (Standard aus); mehrere Personen ohne Rollen; die PWA erzeugt das Secret eines Eingangswegs, zeigt es einmal an und speichert es verschlüsselt (nur der Signaturschlüssel bleibt Docker-Secret); Zugänge nur in der PWA, nicht per MCP.
Grund: Empfehlungen aus `docs/admin-pwa/concept.pdf`, von Lino angenommen.

## 2026-12-21: Statistik der PWA und Angriffs-Einblick teilen Kennungen und Texte
Entscheidung: Gründe für Abweisungen haben im Kern eine feste Kennung und einen deutschen Text; die PWA zählt sie, der Angriffs-Einblick des Formular-Backends zeigt sie an einzelnen Anfragen. Neu ist der Zähler `solved` (Paket 6). Sperren und Einzelanfragen gibt es nur im Angriffs-Einblick, Einstellungen und Statistik nur in Torwache.
Grund: Karte F162E562 verlangt dieselben Kennzahlen wie der Angriffs-Einblick (74ECA104) und keine doppelte Funktion.

## 2026-12-22: Nachbesserung nach der Abnahme (f-b5b3f781): Zugänge, Texte, Verlauf, Lücken
Anlass: Die Abnahme fand fünf Abweichungen vom Konzept, das Lino am 20.12. (Review 00091AE7) angenommen hat. Der Auftragstext nannte das Konzept noch offen; die erste Fassung hat es nicht gelesen. Jetzt gilt es.
1. **Zugänge nie per MCP (Entscheidung 4 des Konzepts).** Die Werkzeuge `create_setup_link`, `list_passkeys`, `remove_passkey` sind weg. Dieselben Wege der API verlangen eine Sitzung; das Admin-Token, das auch ein Assistent halten kann, bekommt 403. Den ersten Link schreibt der Dienst beim Start ins Log (Konzept Abschnitt 4), solange niemand einen Passkey hat. Meine frühere Ableitung „jede Funktion auch per MCP“ galt nicht für Zugänge und ist falsch.
2. **Texte je Grund** nach Konzept Abschnitt 5: „Zu schnell abgeschickt“, „Zu viele Versuche von einer Adresse“, „Schon benutzt“, „Abgelaufen“, „Ungültig: …“ (Fälschung, falsche Website, falsche Aktion, falsche Lösung), „geheimer Schlüssel“ statt Secret, kein „Token“. Ein Test verbietet Fachwörter in allen Texten. Die vier „Ungültig“-Gründe behalten je eine Kennung (genauere Zahlen); die PWA darf sie unter „Ungültig“ zusammenzählen.
3. **Verlauf der Zugänge:** Einrichtungslink gemacht, Passkey hinzugekommen, Passkey entfernt stehen mit Zeit, Person und Weg (`api`, `log`) im selben Verlauf (Abschnitt `@access`, den keine Einbindung tragen kann), in derselben Transaktion. Sie stehen nicht im Verlauf der Einstellungen (`list_changes`), sondern unter `GET /admin/v1/access/changes` (nur Sitzung), wie im Konzept „unten auf Zugänge“. Anmeldungen und Abmeldungen stehen nicht darin: Sie ändern keinen Zugang.
4. **Zu Entscheidung 2:** Der letzte Passkey lässt sich nicht entfernen (sonst sperrt man sich aus).

## 2026-12-22: Rückweg bei verlorenem Passkey, IP-Listen und Standardwerte lesbar (Nachforderung f-b5b3f781, Runde 2)
Entscheidung:
1. **Rückweg:** `torwache recovery-link` (Befehl auf der Maschine des Dienstes; Swarm: `docker exec "$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache)" torwache recovery-link`, Compose: `docker compose -f stack.yml exec torwache torwache recovery-link`) schreibt einen Einrichtungslink für einen weiteren Passkey, 15 Minuten, einmal. Wer ihn nutzt, richtet das neue Gerät ein und entfernt danach den verlorenen Passkey (der letzte bleibt, solange es keinen zweiten gibt). Der Befehl öffnet nur die vorhandene Datenbank (ohne sie: Fehler, nichts wird angelegt) und braucht `TORWACHE_DB_FILE` und `TORWACHE_ADMIN_ORIGIN` wie der Dienst. Token, API und MCP erreichen ihn nicht; wer ihn ausführen kann, hat die Maschine, also ohnehin die Datenbank. Im Verlauf der Zugänge steht er als `operator` über `cli`.
2. **Link und Passkey verknüpft:** Wer den Link machte, steht beim neuen Passkey (`linked_by`: `start-up`, `operator` oder `passkey:<Name>`), auch wenn mehrere Links offen sind. Datenbank-Layout 4 (`setup_codes.made_by`; Umstieg aus 3 beim Start, Test).
3. **Gebaut statt zurückgestellt:** `get_defaults` (`GET /admin/v1/defaults`), `get_ip_lists` (`GET /admin/v1/ip-lists`: Zustand, Alter in Stunden, Einträge je geladener Liste) und `refresh_ip_lists` (`POST /admin/v1/ip-lists/refresh`: holt jede geladene Liste sofort; der Pflege-Thread prüft jetzt jede Sekunde statt jede Minute auf den Wunsch). Die Quellen legt weiter der Betrieb fest. Ohne geladene Liste: 400 mit Grund.
Grund: Ohne Rückweg sperrt der verlorene einzige Passkey den Besitzer aus (Abnahme N1); das Token als Rückweg gäbe einem Assistenten wieder Zugang (Entscheidung 4 des Konzepts). Der Befehl auf der Maschine ist der Weg, den nur der Betrieb hat.

### Damals zurückgestellt
Personen, Assistenten-Schlüssel, Passwort-Weg, geheime Schlüssel, gelöschte Wege und Werkzeugnamen: mit „Verwaltungsseite“ (unten) erledigt bis auf die
Anzeige gelöschter Eingangswege in der Übersicht (Zahlen und Verlauf bleiben in der Datenbank; erledigt, siehe 24.12.).

## 2026-12-21: Betrieb über Skripte im Branch `deploy` (Karte 9B6E4235)
Entscheidung: `setup.sh`, `update.sh`, `backup.sh`, `restore.sh`, `healthcheck.sh` nach dem Muster newsletter-rs, ein Satz für Compose und Swarm, POSIX-sh ohne weitere Werkzeuge. `.env` hält Betriebsart und das festgehaltene Image (Digest oder Tag, nie `latest`); Sicherung heißt: Dienst kurz anhalten, Volume samt Schlüsseln packen. `update.sh` holt nur `deploy` mit Tiefe 1, hält bei Konflikten und eigenen Commits vor jeder Änderung an und verkleinert den Git-Ordner nur ohne Eigenes.
Grund: Ein Weg je Vorgang statt Handbefehle in der Anleitung; ein Rückweg braucht ein Image, das sich nicht unter dem Namen ändert.

## 2026-12-21: Startwerte in `settings.local.toml`, `torwache.toml` bleibt Beispiel
Entscheidung: `setup.sh` schreibt die Startdatei mit dem Host als nicht versionierte Datei; die Übernahme eines alten Betriebs kopiert die bisherige. `stack.yml` liest `TORWACHE_SETTINGS_FILE`. Ergänzt „Betriebsdateien aus main und Hostwechsel nach dem Start“ (20.12.): `set-host.sh` bleibt der Weg nach dem Start.
Grund: Eine versionierte Datei darf der Betreiber nicht ändern müssen, und Swarm lehnt einen geänderten Config-Inhalt ab; so kann das Beispiel sich ändern, ohne einen Betrieb zu brechen.

## 2026-12-22: Externe Domains mit DNS-Prüfung (Karte 43942973)

Entscheidung: Eine Domain (`check.kunde.example`) wird über API (`/admin/v1/domains`) und MCP (`add_domain`, `check_domain`, `list_domains`, `remove_domain`, `get_embed_code`) eingetragen, in einer eigenen Tabelle `domains` gespeichert (`CREATE TABLE IF NOT EXISTS`, kein neuer `user_version`, ältere Programme ignorieren sie). Aktiv wird sie nur durch eine bestandene Prüfung (`domains::check`: CNAME-Kette bis 8 Schritte, A, AAAA; falsche IPv4 oder abweichende IPv6 sind Fehler, fehlendes AAAA nur ein Hinweis); jede spätere Prüfung kann sie wieder abschalten. Die Server-Adresse kommt aus `TORWACHE_PUBLIC_HOST`/`TORWACHE_PUBLIC_IPS`. Die Prüfung fragt über den Trait `Resolver`; echt ist `UdpResolver` (eigener kleiner DNS-Client, keine neue Abhängigkeit), in Tests ein simulierter Name-Server auf Loopback. Sobald eine Domain eingetragen ist, antworten nur die Browser-Wege (api.js, challenge, solve) ausschließlich unter aktiven Domains (`421`); `verify`, `siteverify` und `healthz` bleiben hostunabhängig, weil die Gastserver sie unter internen Namen aufrufen. Ohne eingetragene Domain ändert sich nichts.
Grund: Kunden sollen Torwache unter eigener Adresse nutzen; TLS bleibt beim Reverse-Proxy. Unterschiedliche IPv6 würden Besucher still zu einem anderen Server schicken, darum Fehler.

Nachtrag nach Abnahme f-c5bd31bb: Der Servername aus `TORWACHE_PUBLIC_HOST` wird immer bedient; die Antwort beim Eintragen trägt `notice` (ab der ersten Eingabe nur noch aktive Domains). Eine Prüfung, die den DNS-Server nicht erreicht (`Report::inconclusive`), schaltet eine aktive Domain nicht ab und merkt sich nur den Hinweis. NXDOMAIN mit CNAME in der Antwort behält die Kette (Meldung „Kette endet bei …“). Die drei Variablen stehen in `deploy/stack.yml` und werden von `update.sh` aus einem laufenden Container übernommen; leere Werte sind „nicht gesetzt“.

Nachtrag 2026-12-22 (Karte 2699EF73): Scheitert die A- oder AAAA-Abfrage zum Servernamen, gilt die Liste der Server-Adressen dieser Familie als unvollständig: eine nicht gefundene Adresse ist dann weder richtig noch falsch (`inconclusive`). Nachweisliche Fehler der anderen Familie zählen weiter; NOERROR ohne Antwort ist weiter „keine Adresse“. Ergänzt nach Abnahme f-1aaef3fa: Hat die Domain keinen A-Eintrag und ist wegen der gescheiterten A-Abfrage keine IPv4 des Servers bekannt, ist die Prüfung ebenfalls unvollständig. Grund: Eine einzelne verlorene Abfrage hat eine funktionierende Domain abgeschaltet und zum Löschen richtiger Einträge geraten.

Nachtrag 2026-12-22 (Karte 9832BE14): Hat der eingestellte Servername weder A noch AAAA (NOERROR ohne Antwort), nennt die Meldung genau das und verlangt nicht, `TORWACHE_PUBLIC_HOST` einzustellen. Grund: Der Wert ist gesetzt, der Betreiber hätte am falschen Ort gesucht. Die aktive Domain wird in diesem Fall weiter abgeschaltet (kein DNS-Ausfall, sondern ein echter Fehler).

## 2026-12-22: „Was ist neu“ kommt aus `CHANGELOG.md` im Image
Entscheidung: `CHANGELOG.md` (deutsch, für Betreiber) liegt im Image; `update.sh` zeigt vor der Rückfrage die Zeilen, die das laufende Image nicht kennt.
Grund: Wie bei der Vorlage newsletter-rs gehört die Liste zum Image, nicht zu den Betriebsdateien, die schon weiter sein können.

## 2026-12-22: Die Rate bremst, sie sperrt nicht (Karte 10111EFA)
Entscheidung: Über die Rate wird keine Aufgabe mehr abgelehnt. Ab `raise_at` (40) 2 Bit mehr, ab `slow_at` (128) 4 Bit mehr, etwa die 16-fache Arbeit;
zusammen mit weichen Signalen höchstens 6 Bit. `reject_at` heißt jetzt `slow_at` (gespeicherte Werte werden beim Öffnen der Datenbank umbenannt, ohne neuen `user_version`; eine ältere Version startet nur dann nicht mehr, wenn die Schwelle selbst gesetzt war), Zähler `rate_slowed`
statt `rate_limited`, die Antwort 429 entfällt. Löst die Ausnahme „Rate je IP“ aus KONZEPT.md Abschnitt 14 Nr. 5 und das 429 aus „Rate in festen Fenstern“ (15.12.) ab;
Fenster, IPv6 je /64 und die Absendergrenze bleiben.
Grund: Menschen und Massenversender teilen sich Adressen; Fehlalarm-Budget null. Mehr als 4 Bit würde auf schwachen Handys an die 60 Sekunden
eines Versuchs im Widget heranreichen.
Folge: Es gibt keine feste Obergrenze je Adresse mehr (vorher 127 Anmeldungen je 5 Minuten). Ein Versender mit viel Rechenleistung zahlt je Anmeldung
die 16-fache Arbeit, wird aber nicht gestoppt.

Abnahmekriterien (Karte 10111EFA), gemessen nur lokal im Mischverkehr-Test (`bot_classes.rs`, `false_positive.rs`):
1. Ein Besucher am Anschluss eines Massenversenders bekommt immer eine Aufgabe und wird angenommen: 0 von 10 abgewiesen, auch nach 2000 Anfragen derselben Adresse, mit Standardwerten und jeder Beispieldatei.
2. Der Massenversender wird gebremst: ab der 128. Aufgabe je 5 Minuten 4 Bit mehr (16-fache Arbeit); 200 Anmeldungen kosten ihn mindestens das Sechsfache von 200 Besuchern an eigenen Anschlüssen.
3. Die Aufgabe bleibt lösbar: höchstens 6 Bit über der Grundschwierigkeit.

## 2026-12-22: Zweite Schwelle über eine Stunde, Standardwerte bleiben (Karte 304ABAF8)
Entscheidung: `raise_at` = 40 und `slow_at` = 128 je 300 s bleiben. Zusätzlich gilt ab 4 × `slow_at` Aufgaben je IP in einer
Stunde derselbe Zuschlag wie ab `slow_at` (4 Bit), ohne eigene Einstellung. Abgelehnt wird weiterhin niemand; die IP bleibt
höchstens eine Stunde im Speicher (bisher: so lange wie das Fenster, Standard 5 Minuten).
Grund: Fehlalarm-Budget. Niedrigere Werte träfen Büro und Mobilfunk-NAT (20 Personen in einem WLAN brauchen 25 bis 40
Aufgaben, KONZEPT.md Abschnitt 7), höhere halfen dem Versender. Wer unter 40 je 5 Minuten bleibt (bis 468 je Stunde), merkt
nichts; wer in einer Stunde über 512 kommt, rechnet nur länger. Ohne die Stunde zahlte ein Versender mit 127 je Fenster
(rund 36.000 am Tag) im Mittel nur das 3-Fache statt jetzt des 11,7-Fachen (KONZEPT.md Abschnitt 7, Bericht vom 21.12., Schwäche 6).

## 2026-12-22: Verteilter Versand wird gemeldet, nicht erschwert (Karte F77A2CEB)
Entscheidung: `surge` je Einbindung: diese oder die letzte Stunde hat mindestens 100 Aufgaben und mindestens das Dreifache
der üblichen Spitzenstunde (Median der Tagesspitzen aus bis zu 7 Tagen, mindestens ein Tag Verlauf). Berechnet aus den
vorhandenen Stundenzahlen, ohne IP-Adressen; in Statistik (API und MCP) und einmal je Stunde im Log. Keine Einstellung,
kein Zuschlag.
Grund: Ohne fremde Netzdaten ist nur die Summe je Einbindung sichtbar, und die trifft bei einem Zuschlag alle Besucher,
auch bei einer echten Aktion („IP-Listen zuerst nur zählen“, gleiche Abwägung). Nicht erreichbar: Versand unter der Schwelle,
langsames Anwachsen, Wellen über vier Tage, Botnetze über Privatanschlüsse.

- 22.12.2026: Die Betriebsskripte starten und erneuern den Swarm-Dienst mit `--detach` und warten nur selbst, mit Zeitgrenze (`wait_healthy`). Grund: ohne `--detach` wartet Docker bei einem Image, das nicht startet, ohne Ende; nach gescheitertem Rückweg hingen `restore.sh` und `update.sh`.

## 2026-12-22: Verwaltungsseite (Karte A104FE9D, Konzept Review 00091AE7)
Entscheidung:
1. **Technik:** Vite und Svelte mit shadcn-Bausteinen nach der Newsletter-Oberfläche, ohne SvelteKit. Die gebaute Seite steckt im Programm (kein zweiter Container), ausgeliefert nur mit `TORWACHE_ADMIN_ORIGIN`, mit strenger Content-Security-Policy. Vite 8.4.5 wegen GHSA-p4f5-76q4-ffq7.
2. **Geheime Schlüssel:** Ohne `secret_file` erzeugt der Dienst sie, zeigt sie einmal und speichert sie mit AES-256-GCM, Schlüssel abgeleitet aus dem Signaturschlüssel. Kein zweites Secret für den Betrieb; `secret_file` funktioniert weiter.
3. **Zugänge:** Personen mit mehreren Passkeys, Einladung per Link, optional Benutzername und Passwort (Argon2, Standard aus), mehrere Assistenten-Schlüssel mit Recht. Datenbank-Layout 5. Das Admin-Token bleibt für Skripte. `recovery-link` legt eine neue Person an.
4. **Werkzeugnamen** nach Konzept (`create_integration`, `update_integration`, `delete_integration`, `update_defaults`, `get_stats`, `rotate_integration_secret`); die alten (`set_integration`, `remove_integration`, `set_defaults`, `get_statistics`) bleiben als Alias aufrufbar, werden aber nicht aufgelistet (Brain-Entscheidung zur Frage 5B38210B), damit jede Funktion genau einmal angeboten wird.
5. **Domains** ist ein fünfter Menüpunkt über das Konzept hinaus, weil die externen Domains (Karte 43942973) sonst keine Oberfläche hätten.
6. **Kein Rechtemodell für Personen:** Jede angemeldete Person darf alles (Konzept). „Keine Rechte“ heißt: nicht angemeldet (Anmeldeseite) oder Link abgelaufen.
7. **Rückweg und Anmeldung im mitgelieferten Betrieb** (Abnahme f-b5b3f781, M1 und M2): Der Befehl ist im Swarm `docker exec "$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache)" torwache recovery-link`, mit Compose `docker compose -f stack.yml exec torwache torwache recovery-link` (ersetzt die Angabe im Rückweg-Eintrag oben). `setup.sh --admin-url` und `--public-url` schreiben `.env`; `update.sh` und die Übernahme einer Sicherung behalten die Werte.
Grund: Lino will die Funktionen für Menschen und Agenten gleich, jede genau einmal.

## 2026-12-22: Listen-Flut kostet mehr, Standard bleibt „nur zählen“ (Karte 14938AD6)
Entscheidung: Bei `raise` zählt jede IP-Liste je Einbindung zusätzlich als Ganzes, im Fenster der Rate; ab `rate.slow_at` (128) bekommen ihre Adressen 4 Bit statt `extra_bits` (Zähler `<liste>_slowed`). Keine neue Einstellung, `rate.mode = "off"` schaltet es mit ab, Ausnahmeliste gilt. Die Standardmodi bleiben `count`, gesperrt wird nie.
Grund: Verteilt über viele Listen-Adressen greift die Rate je Adresse nicht. Ein einzelner Besucher zahlt wie bisher, erst eine Flut wird teurer. `slow_at` statt `raise_at` (40), weil echte Menschen über gemeinsame Rechenzentrums-Ausgänge (VPN, Privacy-Relays) 40 je 5 Minuten eher erreichen. Den Standard auf `raise` zu stellen, braucht weiterhin Pilotzahlen und eigene Entscheidung (05.12.).
Verhältnis zu F77A2CEB (verteilter Versand nur melden): Dort träfe ein Zuschlag alle Besucher; hier nur Adressen der Liste und nur, wo `raise` gewählt ist. Die Stunden-Schwelle aus 304ABAF8 gilt nur je Adresse, nicht für Listen.
Grenze: Die Aufgabe bleibt lösbar, ein rechnender Angreifer kommt durch; unter 128 je Fenster greift die Flut-Stufe nicht. Während einer Flut zahlen auch echte Besucher derselben Liste die 16-fache Arbeit.
Abnahme (`bot_classes.rs`, lokal): 200 Anmeldungen von 200 Tor-Adressen kommen an, ab der 128. Aufgabe der Liste 4 statt 2 Bit (2.156 statt 800 Arbeitseinheiten); im Standard 16 Bit wie vorher.

## 2026-12-22: Hinweis auf Automatisierung nimmt `HeadlessChrome` dazu (Karte AF2A7CFC)
Entscheidung: Das Widget meldet `automation` auch, wenn `navigator.userAgent` `HeadlessChrome` enthält. Keine weiteren Browsermerkmale.
Grund: Ein Startparameter versteckt `navigator.webdriver`, der Name bleibt. Das ist Selbstauskunft per User-Agent (KONZEPT Abschnitt 4, „später, falls gebraucht“), kein Fingerabdruck und kein brüchiges Headless-Merkmal; kein Browser für Menschen nennt sich so, also kein Fehlalarm.
Grenze: Wer den User-Agent ändert, mit sichtbarem Fenster fährt oder ein eigenes Programm schreibt, bleibt unerkannt; serverseitig ist das nicht prüfbar. Darum nur ein Hinweis, Standard `count`.

## 2026-12-22: Klartext zum falschen Wert ganz deutsch (Karte 2484F177)

Entscheidung: `problem` baut den deutschen Text aus der gespeicherten Zeile (`is_host_name`, `is_sitekey`, dieselben Prüfungen wie beim Speichern) statt die englische Prüfmeldung einzusetzen, und nennt die Einbindung im Text und im Weg zum Beheben. Zustand und Prüfung bleiben unverändert; API-Fehler und Log bleiben englisch.
Grund: Beim Durchlauf für die Abnahme stand im deutschen Hinweis ein englischer Satz, dazu „Die Standardwerte enthält“ und `<Name>` als Platzhalter.

## 2026-12-22: CNAME auf den Servernamen ist für sich richtig (Karte 43942973)

Entscheidung: Führt die CNAME-Kette über `TORWACHE_PUBLIC_HOST`, werden die Adressen am Ende nicht mehr mit denen des Servers verglichen. Scheitert eine Abfrage zum Servernamen, bleibt es bei „nicht abgeschlossen“ (Karte 2699EF73).
Grund: Antwortet der Servername wechselnd (Round Robin, neue Adresse bei DynDNS), lehnte die Prüfung einen richtigen CNAME als „anderer Server“ ab und riet zu genau diesem CNAME; im Lauf gegen echtes DNS gesehen (`www.github.com` auf `github.com`).

## 2026-12-22: Nachbesserungen aus der Abnahme der Verwaltungsseite (f-1fca3433)
Entscheidung:
1. `rejected` ist die Summe aller gezählten Gründe der Art „abgewiesen“, auch die beim Lösen (`too_early`, `bad_solution`) und bei fremder Herkunft (`bad_origin`), nicht mehr `verification - ok`.
2. Ein Einrichtungs-Link ohne Person (Rückweg) mit einem vorhandenen Namen gibt dieser Person einen weiteren Passkey. Wer einen solchen Link hat, darf ohnehin alles (kein Rechtemodell für Personen).
3. Eigene Domains: Die Sperre ab der ersten Domain bleibt (Karte 43942973). Die Verwaltungsseite fragt davor nach und zeigt auf der Übersicht, wenn keine Domain aktiv ist. `GET /admin/v1/domains` trägt `notice` auch ohne Domain.
Grund: Zahlen und Gründe widersprachen sich; der Rückweg verlangte einen zweiten Zugang; eine ungeprüfte Domain nahm Formulare unbemerkt vom Netz.

## 2026-12-22: „Sicherheitsprüfung abgeschlossen“ in den Einstellungen abschaltbar (Karte 4E74AE45)
Entscheidung: Neue Einstellung `done_message = "on"|"off"` in `[defaults]` und je Einbindung, Standard `on`, änderbar per Datei (neue Datenbank), API und MCP. Bei `off` sagt die Antwort auf `challenge` `done_message: false` (sonst fehlt das Feld), und das Widget verhält sich wie bei `hide-complete`; `data-status` bzw. `status` am Formular geht vor. Ersetzt für die Darstellung den Satz vom 21.12., sie gehöre nur zur Seite.
Grund: Lino will die Zeile überall abschalten können, ohne eingebauten Code zu ändern. Ein An/Aus-Schalter statt der drei Werte von `data-status`, weil nur der Abschluss verlangt ist. Eine Verwaltungsseite bekommt die eigenständige Torwache hier nicht (PR 56 offen; der Schalter für Menschen kommt auf die Torwache-Seite im Newsletter-System).
Grenze: Ein älteres Image kennt den Schlüssel nicht und startet mit gespeichertem Wert nicht; vor einem Rückweg mit `null` zurücknehmen.

## 2026-12-22: Verteilter Versand auch über 24 Stunden melden (Karte F77A2CEB)
Entscheidung: Ergänzt „Verteilter Versand wird gemeldet, nicht erschwert“: Greift die Stunde nicht, wird die Summe der letzten
24 Stunden geprüft (mindestens 300 Aufgaben und das Dreifache eines üblichen Tages, Median aus bis zu 7 Tagen, ein voller Tag
Verlauf vor dem Zeitraum). `surge` trägt dazu `hours` (1 oder 24); das Log meldet je Zeitraum einmal. Weiter nur Meldung,
keine Einstellung, keine IP-Adressen.
Grund: Wer unter 100 je Stunde blieb, war unsichtbar, auch mit rund 2.400 am Tag auf einem Formular mit 20. Das ist aus den
vorhandenen Stundenzahlen erkennbar. Die 300 halten Schwankungen kleiner Formulare (20 auf 200) heraus.

## 2026-12-22: „Hinweis nach der Prüfung“ als Zeile der Einstellungen in der Verwaltungsseite (Karte A104FE9D)
Entscheidung: Ein/Aus als weitere Zeile der vorhandenen Einstellungen (Standardwerte und je Eingangsweg), mit „Zurücksetzen“
wie dort üblich; dieselben Worte wie im Verlauf. Löst den Satz „Eine Verwaltungsseite bekommt …“ aus 4E74AE45 ab.
Grund: Lino will den Hinweis in den Torwache-Einstellungen abschalten können; keine neue Seite, kein zweiter Weg.

## 2026-12-22: Vierfache Rechenarbeit, schnellerer Löser im Widget (Karte 4B399C1C)
Entscheidung: Die eingebaute Schwierigkeit ist 18 statt 16 Bit (auch in der Beispieldatei). Das Widget rechnet SHA-256 jetzt selbst im Worker (eigener
Code, Zwischenstand vor der Nonce einmal) statt mit einem Web-Crypto-Aufruf je Versuch; ist das Skript langsamer (kein JIT), nimmt es weiter Web Crypto.
Kein Zuschlag führt über 22 Bit; `rate` behält bei 18 Bit Grundwert die vollen +4. Protokoll und Testvektoren bleiben gleich. Gespeicherte Werte in
bestehenden Datenbanken werden nicht umgeschrieben.
Grund: Ein eigenes Programm rechnet immer nativ. Den Abstand zum Browser verkleinern kostet nur den Angreifer: mit dem Löser aus der Bot-Messung
(400 Aufgaben je Stufe, Loopback-Rechner M4 Pro) im Mittel 17,2 ms bei 16 Bit und 66,7 ms bei 18 Bit (Median 11,6 und 44,9).
Verworfen: Bindung an die Besucheradresse (Mobilfunk wechselt sie, das träfe Menschen und kostet den Angreifer nichts), kürzere Gültigkeit oder
längeres Mindestalter (verteuern das Rechnen nicht), WebAssembly (strenge CSP verbietet es), 19 Bit (Rate hätte unter 22 Bit nur noch +3,
ohne JIT achtfache Wartezeit).

Fehlalarm-Budget, gemessen mit `browser/solver.spec.mjs` (gleiche Nonce, 1,2 Mio. Versuche, alter Weg gegen Widget): Chromium 8,7-mal,
Firefox 13,8-mal, WebKit 3,9- bis 4,4-mal so schnell. Vier wäre Gleichstand bei 18 gegen 16 Bit, also wartet niemand mit JIT länger als vorher.
Die volle Browser-Suite lehnt keinen Besucher ab.
Bekannter Preis: Ohne JIT (Sperrmodus) rechnet das Widget wie bisher, also viermal so lange (Chromium ohne JIT auf M4 Pro etwa 0,5 s im Mittel,
auf vierfach langsamerem Gerät geschätzt 2 s; hinter einem Massenversender mit 22 Bit etwa eine Minute).
Damit dort nicht mehr Versuche scheitern als vorher (Fehlalarm-Budget), darf ein Versuch im Widget jetzt 240 statt 60 Sekunden dauern, bei viermal
so viel Arbeit also dieselbe Abbruchquote; die Aufgabe gilt 300 Sekunden. Eine hängende Anfrage gibt das Widget weiter nach 60 Sekunden auf.
Nicht gemessen: echte schwache Handys (die CPU-Drosselung von Chromium erfasst Worker nicht).
Folge: Wer eine Grundschwierigkeit über 18 Bit einstellt, bekommt entsprechend kleinere Zuschläge.

## 2026-12-23: Deployment wie die Vorlage Todolino (Karte 63514499)

Grund: Alle Server-Projekte sollen gleich eingerichtet und betrieben werden (Regelwerk, Prüfung
`tools/regelwerk_pruefen.py`).

- Swarm hat die Dateien der Vorlage (`deploy/swarm/`, `scripts/swarm-deploy.sh`, `.env.example`, `docs/BETRIEB.md`)
  mit einem Stack `deploy/swarm/stack.yaml`. `scripts/swarm-deploy.sh` ist der einzige Weg zum Ausrollen; die
  Skripte im Wurzelordner nutzen ihn, `./update.sh` ruft im Swarm `deploy/swarm/update.sh`. Compose bleibt wie bisher
  (`deploy/stack.yml`). Ersetzt für Swarm „Ein Stack für Compose und Swarm“ (20.12.).
- Neue Swarm-Einrichtungen haben Schlüssel nur als Swarm-Secrets; `backup.sh` liest sie aus dem laufenden Container.
  Bestehende behalten Secret-Namen, Volume und Netz.
- Ein Port wird nur geöffnet, wenn `TORWACHE_PORT` gesetzt ist (`stack.port.yaml`); bestehende Installationen
  bekommen durch das Update keinen offenen Port. Ersetzt „Kein veröffentlichter Port“ (20.12.) für neue Einrichtungen.
- Images baut und pusht `publish.yml` bei jedem Push auf main und bei `v*`-Tags (amd64 und arm64, nach den
  Container-Tests): `sha-<commit>`, `latest`, Versionen, mit OCI-Labels. Ersetzt „Paket nach GHCR nur auf Knopfdruck“
  (20.12.) und das Tag ohne `sha-`. Kein Deploy: Server holen den Stand erst mit `update.sh`.
- Browser-Tests halten `mailto:`, `tel:` und `sms:` im Browser fest (`browser/e2e-system-links.mjs`).

Begründete Abweichungen von der Vorlage (Torwache ist ein Dienst mit SQLite, ohne Datenbankserver, eine Instanz):


- Abweichung MARIADB: Torwache speichert in SQLite auf dem Volume; ein Datenbankserver wäre ein zweiter Dienst ohne Nutzen.
- Abweichung ADR: Die Entscheidungen stehen seit Beginn gesammelt in dieser Datei.
- Abweichung VORLAGE-DATEI[deploy/swarm/placement.sh]: Es gibt nur eine Instanz auf dem Knoten mit den Daten; die Platzierung steht fest im Stack.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.anthropic.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.github.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.mail.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.openai.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.pinned.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.push.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.s3.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.settings.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[deploy/swarm/stack.settings-previous.yaml]: Zusatz für eine Funktion von Todolino (KI, GitHub, E-Mail, Push, S3, Konfigurationsschlüssel, feste Replikate), die Torwache nicht hat.
- Abweichung VORLAGE-DATEI[docs/GITHUB-APP-EINRICHTUNG.md]: Torwache hat keine GitHub-Anbindung.
- Abweichung VORLAGE-DATEI[scripts/*db*.sh]: Daten und Schlüssel sichern und holen `backup.sh` und `restore.sh` (ein SQLite-Volume, kein Datenbankserver).
- Abweichung VORLAGE-STACK[command]: Das Image startet den Dienst selbst.
- Abweichung VORLAGE-STACK[order: start-first]: SQLite verträgt nur einen Schreiber; die alte Instanz muss vor der neuen enden.
- Abweichung VORLAGE-STACK[dienst migrate]: Der Dienst passt seine Datenbank beim Start selbst an.
- Abweichung VORLAGE-SECRET[db_password]: Es gibt keinen Datenbankserver.
- Abweichung VORLAGE-SECRET[bootstrap_token]: Den ersten Zugang gibt `admin_token`; `bootstrap_token` wäre ein zweites Secret für dasselbe.
- Abweichung VORLAGE-SECRET[*_key]: Anbindungen (KI, GitHub, Push, S3, Konfigurationsschlüssel) gibt es nicht; die eigenen Schlüssel heißen `torwache_key`, `admin_token`, `contact_secret`.
- Abweichung VORLAGE-SECRET[github_app_client_secret]: Torwache hat keine GitHub-Anbindung.
- Abweichung VORLAGE-SECRET[smtp_password]: Torwache verschickt keine Mails.
- Abweichung VORLAGE-SECRET[settings_key_previous]: Es gibt keinen Konfigurationsschlüssel zum Rotieren.

## 2026-12-23: Verwaltungsseite im Swarm nach Vorlage (PR 56 mit main zusammengeführt, Karte A104FE9D)
Entscheidung: `deploy/swarm/setup.sh` fragt nach der Adresse der Verwaltungsseite (und der öffentlichen Adresse für die
Einbau-Anleitung) und setzt dann `TORWACHE_ADMIN_ADDRESS=0.0.0.0:8081`; `./setup.sh --mode swarm` reicht `--admin-url`,
`--public-url`, `--public-host` und `--public-ips` dorthin weiter. Port 8081 wird weiter nie am Knoten geöffnet: Der
Reverse Proxy hängt dafür im Stack-Netz.
Grund: main hat die Swarm-Einrichtung auf die Vorlage umgestellt; ohne die Frage wäre die Verwaltungsseite dort nur per
Handeintrag einschaltbar gewesen.
Nachtrag: Die Stufen beim Rechenaufwand folgen dem neuen Standard (Karte 4B399C1C): „Normal“ ist 18 Bit, „Leicht“ 16, „Hoch“ 20, „Sehr hoch“ 22.

## 2026-12-23: Konzept-Nachtrag auf den Stand gebracht (Karte 29214EA5)
Entscheidung: KONZEPT.md Abschnitt 15 bleibt der eine Nachtrag und wird ergänzt: Einbau ins Newsletter-System wie gebaut, Formular-Backend über die eigenständige Torwache (Lino, 21.12.: eigenständiger Betrieb soll auch für die Formulare genutzt werden; ersetzt „Formular-Server ruht“ vom 20.12. insoweit), Regel „jede Funktion in PWA und MCP genau einmal“, Fallbeispiel Wiederholungsangriff als offene Anforderungen. „Branch `deploy` ohne Verlauf“ heißt: ohne Quelltext und Verlauf von `main`; Anhängen und Fast-Forward bleiben (20.12.).
Grund: Der Nachtrag vom 20.12. war durch Linos Vorgabe vom 21.12. und den gemergten Newsletter-Einbau überholt.

## 2026-12-23: Siegel im Absendeknopf (Karte EE547697)
Entscheidung: Das Widget zeichnet das Siegel der Designsprache selbst als `canvas.torwache-seal` in den ersten
Absendeknopf des Formulars, standardmäßig an. Abschalten je Formular mit `data-seal="off"` bzw. `seal`, gestalten mit
CSS (Größe, `color`, `--torwache-seal-accent`); keine Servereinstellung. Knopftexte und Statuszeile bleiben wie sie
sind. Die Grundregel steht in einem konstruierten Stylesheet mit der Gewichtung eines `canvas`-Selektors, damit jede
Klasse der Seite gewinnt und eine strenge CSP nicht stört.
Grund: Das Siegel soll aussehen wie in der Vorlage und zur Website passen, ohne Funktionen oder Texte der Seite zu
ändern. Die Verwaltungsseite (PR 56) kam während des Baus auf main und bekommt die Designsprache in einem eigenen Schritt (nächster Eintrag).

## 2026-12-23: Verwaltungsseite in der Designsprache (Karte EE547697)
Entscheidung: Die Seite übernimmt die Vorlage: Seitenleiste mit doppeltem Rahmen und Zierband (am Handy untere Leiste),
gerade Ecken, ein Siegel je Eingangsweg (ganz = geschützt, zerrissen = abgeschwächt oder Fehler, leere Ringe = aus;
der Zustand steht immer auch als Text daneben), Verlauf als Linienband mit roten Rissen. Die Schriften Bodoni Moda und
Libre Franklin (SIL OFL, Lizenzen unter `frontend/public/licenses/`) liegen als Dateien im Programm. Bedienung,
Seiten und Texte bleiben; nur die Legende des Verlaufs heißt jetzt „Linien: bestanden. Rote Risse: abgewiesen.“
Grund: nur das Aussehen ändert sich. Nichts von fremden Servern (CSP `default-src 'self'`, Datenschutz).

## 2026-12-23: Bewegungen der Verwaltungsseite (Karte EE547697)
Entscheidung: Gebaut sind die Bewegungen der Designsprache aus Bordmitteln (CSS, Web Animations, Svelte), ohne neue
Abhängigkeit; `frontend/src/lib/motion.ts` sammelt sie. Bei „weniger Bewegung“ steht jeder Endzustand sofort.
Die aufklappende Auswahl gibt es nur, wo der Browser `appearance: base-select` kann; sonst bleibt seine eigene Liste.
Nicht in der Verwaltung: Prüfung bestanden, abgewiesen, wandernde Lücke und Siegel im Absendeknopf zeigt das Widget;
die Verwaltung prüft nichts. „Abschicken“ wartet nie auf eine Zeichnung; nur das Speichern lässt den Haken 0,4 s
stehen und das Löschen das Siegel 0,5 s reißen, die Daten sind dann schon gespeichert.

## 2026-12-23: Baukarten zur Einbettung, zuerst der Kern im Newsletter-Pilot (Karte 29214EA5)
Entscheidung: Fünf Baukarten in KONZEPT.md Abschnitt 15; zuerst hebt das Newsletter-System seinen festen Stand von
`verification` an. Das Siegel im Absendeknopf bleibt dort dabei abgeschaltet und ist eine eigene Karte.
Grund: Der Pilot wies vielgenutzte Adressen noch ab (Fehlalarm-Budget null). Das Siegel ist sichtbar neu und braucht
erst Linos Ja.

## 2026-12-23: HIG-Maß der Verwaltungsseite und Bilder dafür
Entscheidung: Jedes Bedienelement ist mindestens 44 × 44 px treffbar (Test in `browser/admin.spec.mjs`, gemessen an dem, was ein Finger trifft). Die Einstellungstabelle steht erst ab 1024 px dreispaltig. Bilder aller Ansichten entstehen nur auf Anforderung bei GitHub (`screenshots.yml`), nicht bei jedem PR.
Grund: Apple HIG; auf dem Tablet war das Netz-Feld 26 px breit. 270 Bilder je PR wären verschwendet.

## 2026-12-24: Verwaltungsseite näher an der Vorlage (Karte EE547697)
Entscheidung: Dreiteiliges Zahlenband auf der Eingangsweg-Seite, IP-Listen mit Stand rechts und Warnung oben, Zeitraum
rechts neben der Überschrift, Zugänge in der Reihenfolge Personen, Assistenten, Passwort, leere Ringe beim Anmelden.
Was weiter abweicht, hängt an Funktionen oder Daten des Produkts (fünf Menüpunkte in der Seitenleiste, kein
Hell/Dunkel-Schalter, keine Formularvorschau, keine Zahlen zur Vorwoche oder Wartezeit, Zeilen der Standardwerte).
Grund: nur das Aussehen ändert sich; die Vorlage zeigt Dinge, die es im Produkt nicht gibt.

## 2026-12-24: Gelöschte Eingangswege 13 Monate sichtbar (Karte 6719739B)
Entscheidung: Gelöscht ist, wessen letzte Zeile im Änderungsverlauf „remove“ ist und nicht älter als 396 Tage. Keine neue
Tabelle. `list_integrations` (`GET /admin/v1/integrations`) führt sie getrennt unter `removed` (`name`, `title`,
`removed_at`, `visible_until`); Zahlen und Änderungen kommen über `get_stats` und `list_changes` wie bisher.
`get_integration` bleibt für sie „gibt es nicht“: Einstellungen und Schlüssel gehören nicht mehr dazu. Nach 396 Tagen
liefern Liste, Statistik und Verlauf nichts mehr, auch wenn das Aufräumen noch nicht gelaufen ist. Der Verlauf nennt
allgemein nichts Älteres. Wird der Name neu angelegt, ist er wieder ein laufender Eingangsweg.
Die Seite eines gelöschten Eingangswegs zeigt die zwölf Monate bis zur Löschung, nicht die letzten zwölf Monate: sonst
stünde dort gegen Ende der Frist überall 0.
Tageszahlen und Änderungen eines gelöschten Eingangswegs bleiben so, wie sie am Löschtag waren, bis 396 Tage nach dem
Löschen; das Aufräumen nach dem Alter des einzelnen Eintrags lässt sie so lange aus (Abnahme f-7fee7a27). Stundenzahlen
bleiben bei 14 Tagen. Ein neu angelegter Name ist wieder ein laufender Eingangsweg: für ihn gelten wieder 13 Monate.
Grund: Lino 22.12. (nur Statistik und Änderungen). Eine Liste, eine Quelle; ein Abruf je Name hätte Anlegen und Ändern
über MCP, die „gibt es schon“ so prüfen, umgestellt.

## 2026-12-24: Passwort-Anmeldung zählt vor dem Prüfen, höchstens zwei Prüfungen zugleich (Karte BA66FDC9)
Entscheidung: Ein Versuch wird unter derselben Sperre gezählt, in der die Grenze (5 je Name in 5 Minuten) geprüft wird,
also vor dem Hashen; eine gelungene Anmeldung nimmt ihren Versuch zurück. Höchstens zwei Passwort-Anmeldungen werden
gleichzeitig geprüft (je 19 MiB), jede weitere bekommt sofort 429, ohne einen Versuch zu verbrauchen.
Grund: Gleichzeitige Versuche sahen die Grenze nicht (60 von 60 geprüft, Speicher von 11 auf 1163 MB). Ohne feste Zahl
reichen auch viele verschiedene Namen, um den Dienst samt öffentlicher Prüfung zu beenden.
Preis: Wer beide Plätze dauernd belegt, hält Passwort-Anmeldungen auf; die Anmeldung per Passkey ist davon nicht betroffen.

## 2026-12-24: Abweisungen nach Website, Formular und Schritt (Karte 644B1EBA)
Entscheidung: Der Kern zählt jede Abweisung zusätzlich je Einbindung, Tag, Hostname, Formular-Kennung, Schritt (`check`,
`submit`) und Grund; Schnittstelle und Grenzen stehen in `docs/rejections.md`. Eigene Zeilen statt Namen in den vorhandenen
Zahlen, drei neue `Store`-Methoden mit leerem Standard, im Dienst eine Tabelle ohne neuen `user_version` (Rückweg bleibt).
Die Kennung kommt aus `data-form`, nicht aus `action` (die wird geprüft) und nicht aus `id` des Formulars (Einbindungen
ohne Angabe bleiben unverändert). Automatische Wiederholungen meldet das Widget mit `retry`; sie zählen unter `retry` statt
als weitere Abweisung. „Letztes Mal“ nur als Tag. IP-Adressen als Hostname zählen unter `*`.
Grund: Karte: nur Hostname, Formular, Grund und Tageszahl; fremde Angaben begrenzt; alte Einbindungen und Gastsysteme
laufen ohne Änderung. Eine Oberfläche gibt es bewusst nicht.
Nachtrag 2026-12-25: Lino hat das Review zum Entwurf angenommen (24.12.), PR #78 wird nach `main` gemergt. Damit baut
`publish.yml` wie bei jedem Push auf `main` das Image neu; kein Deploy, Server holen den Stand erst mit `update.sh`.

## 2026-12-25: Artefakte nur noch kurz, Bilder nur auf Anforderung (Karte 4D0E8DCC)
Entscheidung: Die CI lädt kein Bild der Abweisungs-Zahlen mehr hoch (Schritt entfernt, der Ablauf selbst bleibt in `npm test`).
Die Bilder der Verwaltungsseite liegen 3 Tage, ein gescheiterter Upload macht den Lauf nicht rot.
Abweichung ARTEFAKT-NUR-ROT: `screenshots.yml` läuft nur auf Anforderung, die Bilder sind sein einziger Zweck (Abnahme), darum auch bei grünem Lauf.
Grund: Actions-Speicher war voll (Vorgabe 9.12.); das Bild zur Karte 644B1EBA ist abgenommen.

## 2026-12-25: Abweisungen nach Website, Formular und Schritt auch in der Verwaltungsseite (Karte FD762E6A, Abnahme f-61f56a6d)
Entscheidung: Eine Karte „Woher die Abweisungen kommen“ auf der Seite des Eingangswegs (auch des gelöschten), dieselben
Zahlen wie `get_rejections`; Zeiträume 7 Tage, 30 Tage, 12 Monate (Zählung je Tag), gleiche Zeilen über die Tage
zusammengezählt. Keine zweite Ansicht auf der Übersicht. Ersetzt „Eine Oberfläche gibt es bewusst nicht“ (644B1EBA).
Grund: Konzept und Linos Regel vom 18.12.: jede Funktion für Menschen in der Oberfläche und für Assistenten per MCP.

## 2026-12-25: Bot-Bericht je Stand neu, alter Bericht bleibt mit Verweis
Entscheidung: Die Bot-Simulation bekommt nach den Gegenmaßnahmen einen neuen Bericht (`berichte/torwache-bottest-2026-12-25/`)
mit Durchkommensquote und Empfehlung je Bot-Klasse. Der vom 21.12. bleibt als Vergleich und verweist oben auf den neuen.
Gemessen auf einem Linux-Rechner von GitHub, Ziel nur der dort selbst gestartete Dienst; Rechenzeiten sind nur innerhalb eines Berichts vergleichbar.
Grund: Die Tabellen vom 21.12. nannten Aussperrungen und Rechenzeiten, die es nicht mehr gibt; Nachträge darüber las man leicht über.

## 2026-12-25: Begonnene Passkey-Anmeldungen werden nicht gespeichert (Karte 9EDC8DE7)
Entscheidung: Die Challenge einer Anmeldung folgt per HMAC aus der `login_id` (Ablaufzeit und Zufall) und einem
Schlüssel, den der Prozess beim Start würfelt. Gemerkt werden nur gelungene Anmeldungen bis zu ihrem Ablauf, damit jede
Antwort einmal zählt. Die Grenze für begonnene Vorgänge gilt nur noch für Einrichtungen, die einen gültigen Link brauchen.
Grund: Wer sich anmelden will, darf nicht daran scheitern, was andere begonnen haben, und der Speicher bleibt begrenzt.
Eine größere Grenze oder das Verdrängen der ältesten Vorgänge hätte das nur verschoben.

## 2026-12-27: Swarm-Test mit kürzerer Beobachtungszeit (Auftrag L-357d)
Entscheidung: `tests/swarm.sh` setzt `monitor` in seiner eigenen Kopie von 30 s auf 10 s; Abschnitt 3 (Update muss scheitern) behält 30 s. Ausgelieferte Dateien bleiben gleich.
Grund: Swarm wartet die Zeit bei jedem Ausrollen und Skalieren ab; der Swarm-Test brauchte 19 Minuten je Architektur.

## 2026-12-30: Verlauf der Standardwerte nach Abschnitt filtern (Karte 8C4F9661)

Die Verwaltungsseite ruft den Verlauf mit `integration=` ab. So wählt die Datenbank zuerst den Abschnitt der Standardwerte aus und begrenzt dann auf 200 Einträge. Änderungen an Eingangswegen können dadurch keine Standardänderung mehr verdrängen.

## 2026-12-30: Ein Zeitraum für Statistik und Monatsverlauf (Karte C9FAC8C3)

„12 Monate“ umfasst den Monat des Stichtags und die elf Kalendermonate davor. Der erste Monat beginnt um 00:00 UTC. Beim Laden hält die Verwaltung den Stichtag einmal fest und reicht denselben Zeitraum an die Zahlenabfrage und die Darstellung weiter.
Bei gelöschten Eingangswegen ist die Löschung der Stichtag, auch für die Abweisungsdetails. Tageswerte enthalten den Tag des Stichtags und erlauben keine Aufteilung innerhalb dieses Tags.
So gehört jeder abgefragte Wert zu einem der zwölf angezeigten Monate.

## 2026-12-30: Einbau-Code mit derselben Adresse in Verwaltung, API und MCP (Karte C1D7767E)

Der Dienst erzeugt den Einbau-Code und die Prüfadresse. Ohne Auswahl verwendet er die einzige aktive Domain, sonst
bei keiner aktiven Domain die konfigurierte öffentliche URL, wenn sie bedient wird. Ohne eingetragene Domain und
ohne öffentliche URL liefert er die bisherige Vorlage mit Platzhalter. Bei mehreren aktiven Domains verlangt er
eine Auswahl und gibt die zulässigen Domains an. Die Verwaltung zeigt diese Auswahl auch beim einmaligen Schlüssel.
Der gemeinsame Code nennt `data-action="default"`, damit die bisherige Standardaktion des API- und MCP-Codes gilt.
Grund ist die abweichende Adresswahl in der Verwaltung. Ein Formular soll von allen drei Wegen denselben Code erhalten.

## 2026-12-30: Wirksame Standardwerte vor dem Speichern aus dem Dienst (Karte CC0DBCFC)

Die Vorschau und das Speichern liefern unter `values` dieselbe Auflösung wie das Lesen der Standardwerte, einschließlich
Herkunft und eingerichteter IP-Listen. Andere Antwortfelder bleiben erhalten. Die Verwaltung zeigt den letzten vom Dienst
aufgelösten Stand und wartet beim Speichern auf die Vorschau des aktuellen Entwurfs.
Grund ist das Zurücksetzen auf die Voreinstellung. Der Browser zeigte dabei die neue Herkunft mit dem alten Wert.

## 2026-12-30: Swarm-Trockenlauf ohne Docker und ohne Kopien (Karte 3C456E19)
Entscheidung: `./setup.sh --mode swarm --dry-run` verlangt weder Docker noch Manager und schreibt nichts in den Betriebsordner. Mit `--restore` liest der Assistent `.env`, `settings.local.toml` und Schlüssel direkt aus der Sicherung (`TORWACHE_PREVIEW_BACKUP`, gilt nur im Trockenlauf); vorhandene Dateien gehen wie beim echten Lauf vor. Kopiert wird nur beim echten Lauf.
Grund: Derselbe Vertrag wie beim Assistenten selbst; der Trockenlauf hatte die `.env` und Schlüssel in den Betriebsordner kopiert.

## 2026-12-30: Begründete Abweichungen in lesbarer Form (Karte 33F4D03F)
Entscheidung: `Abweichung REGEL: Grund` ohne Klammern, wenn die Regel keinen Punkt hat; in `[...]` steht kein `]`, je Datei eine Zeile.
Grund: Der Prüfer (`regelwerk_pruefen.py`) liest leere und geschachtelte Klammern nicht; die elf Begründungen blieben ohne Wirkung.

## 2026-12-27: Kürzere Beobachtungszeit im Swarm-Test zurückgenommen
Entscheidung: `tests/swarm.sh` nutzt wieder die ausgelieferten 30 s.
Grund: Mit 10 s hing auf `main` ein Lauf 53 Minuten beim Zurückspielen in `restore.sh` (Job 161054431938); drei Läufe davor waren grün. Ein Hänger wiegt mehr als 6 Minuten Gewinn.

## 2027-01-02: CI ohne Wiederholung, Prüfungen unverändert
Entscheidung: Ein Push auf `main` sucht zuerst den grünen PR-Lauf mit genau denselben Dateien (`scripts/green_tree.py`, Tests in `tests/green_tree.py`). Gibt es ihn, starten `test` und `container` nicht. Ist etwas unklar (Branch enthielt `main` nicht, ein Job fehlte oder war rot, Lauf älter als 24 Stunden, GitHub antwortet nicht), läuft alles. Ein neuer Commit bricht den Lauf seines PRs ab; auf `main` läuft einer, nur der neueste wartet, ein begonnener läuft zu Ende.
Entscheidung: `tests/operations.sh` und `tests/swarm.sh` laufen gleichzeitig (`tests/side-by-side.sh`), weil beide vor allem auf Container warten. Die Browser-Tests bleiben bei einem Worker, `solver.spec.mjs` und der lokale Bericht messen Rechenzeit.
Grund: Runner sind knapp; alle sechs Läufe auf `main` seit dem 28.12. wiederholten nur den PR-Lauf. Kein Test entfällt.
