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
