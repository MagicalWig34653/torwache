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

## 2026-12-21: Vorarbeit zur Verwaltungs-PWA (Branch `torwache/prework-verwaltung`, kein Merge vor Linos Ja zum Konzept)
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

## 2026-12-22: Nachbesserung nach der Abnahme (f-b5b3f781): Zugänge, Texte, Verlauf, Lücken
Anlass: Die Abnahme fand fünf Abweichungen vom Konzept, das Lino am 20.12. (Review 00091AE7) angenommen hat. Der Auftragstext nannte das Konzept noch offen; die erste Fassung hat es nicht gelesen. Jetzt gilt es.
1. **Zugänge nie per MCP (Entscheidung 4 des Konzepts).** Die Werkzeuge `create_setup_link`, `list_passkeys`, `remove_passkey` sind weg. Dieselben Wege der API verlangen eine Sitzung; das Admin-Token, das auch ein Assistent halten kann, bekommt 403. Den ersten Link schreibt der Dienst beim Start ins Log (Konzept Abschnitt 4), solange niemand einen Passkey hat. Meine frühere Ableitung „jede Funktion auch per MCP“ galt nicht für Zugänge und ist falsch.
2. **Texte je Grund** nach Konzept Abschnitt 5: „Zu schnell abgeschickt“, „Zu viele Versuche von einer Adresse“, „Schon benutzt“, „Abgelaufen“, „Ungültig: …“ (Fälschung, falsche Website, falsche Aktion, falsche Lösung), „geheimer Schlüssel“ statt Secret, kein „Token“. Ein Test verbietet Fachwörter in allen Texten. Die vier „Ungültig“-Gründe behalten je eine Kennung (genauere Zahlen); die PWA darf sie unter „Ungültig“ zusammenzählen.
3. **Verlauf der Zugänge:** Einrichtungslink gemacht, Passkey hinzugekommen, Passkey entfernt stehen mit Zeit, Person und Weg (`api`, `log`) im selben Verlauf (Abschnitt `@access`, den keine Einbindung tragen kann), in derselben Transaktion. Sie stehen nicht im Verlauf der Einstellungen (`list_changes`), sondern unter `GET /admin/v1/access/changes` (nur Sitzung), wie im Konzept „unten auf Zugänge“. Anmeldungen und Abmeldungen stehen nicht darin: Sie ändern keinen Zugang.
4. **Zu Entscheidung 2:** Der letzte Passkey lässt sich nicht entfernen (sonst sperrt man sich aus).

### Was der Verwaltungsteil noch nicht kann (bewusst zurückgestellt, nicht vergessen)
| Teil | Stand | Grund |
|---|---|---|
| Personen mit mehreren Passkeys, Einladen und Entfernen einer Person | **abweichend:** ein Passkey = ein Zugang, sein Name ist der Name der Person; „letzte Person“ ist als „letzter Passkey“ umgesetzt | Das Datenmodell der Personen (Name, Passkeys, Passwort-Schalter) gehört zum Bau der Oberfläche „Zugänge“ (Bild 12); ohne sie wäre es ungenutzt |
| Assistenten-Schlüssel (mehrere, je Recht „Nur lesen“/„Lesen und ändern“, widerrufen) | offen; heute ein gemeinsames Admin-Token aus der Datei | Eigener Bau mit der Oberfläche „Zugänge“, hängt an Entscheidung 4 |
| Benutzername und Passwort als zweiter Weg (Entscheidung 1) | offen | gehört zur Oberfläche „Zugänge“ und braucht eine Passwort-Hashung (Argon2), die noch niemand beauftragt hat |
| Geheimen Schlüssel eines Eingangswegs erzeugen und einmal zeigen, erneuern (Entscheidung 3, `rotate_integration_secret`) | offen; eine neue Einbindung braucht weiter `secret_file` | Secrets müssen verschlüsselt in die Datenbank, der Schlüssel dazu bleibt Docker-Secret: Das ist eine eigene Entscheidung zu Schlüsselablage und Migration der Secret-Dateien |
| IP-Listen ansehen und „Jetzt aktualisieren“ (`get_ip_lists`, `refresh_ip_lists`) | offen; Zustand steht nur in `list_integrations` (`loaded`) und im Log | Braucht Stand, Einträge und Treffer je Liste als neue Anzeige im Kern; die Quellen legt der Betrieb fest |
| Statistik für einen gelöschten Eingangsweg 13 Monate sichtbar („Gelöscht“) | offen | die Zahlen bleiben in der Datenbank, die Übersicht zeigt sie noch nicht |
| Werkzeugnamen des Konzepts (`get_stats`, `create_integration`, `update_integration`, `delete_integration`, `get_defaults`, `update_defaults`) | abweichend: heute `get_statistics`, `set_integration` (anlegen und ändern), `remove_integration`, `set_defaults`; kein `get_defaults` | Umbenennen kostet nichts, bricht aber bestehende Aufrufer; das Brain soll vor dem Bau der Oberfläche die endgültigen Namen festlegen |
