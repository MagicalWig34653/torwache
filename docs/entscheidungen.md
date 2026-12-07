# Entscheidungen (kurze ADRs)

## 2026-12-05: Eigenes öffentliches Projekt, nur Konzept
Entscheidung: torwache ist ein eigenes öffentliches Repository ohne Kunden- oder Geheimdaten; Stand ist ein Konzept ohne Code.
Grund: Weiterverwendbar, kein Kundenbezug im Quelltext; Freigabe zum Bauen erst nach Linos Entscheidung.

## 2026-12-05: IP-Listen zuerst nur zählen, nie allein sperren
Entscheidung: Offene Listen (Tor, Spamhaus DROP, Rechenzentren) zählen nur; Erschweren erst nach Wochen und eigener Entscheidung.
Grund: Hinter diesen Adressen sitzen auch echte Menschen; Fehlalarm-Budget null.

## 2026-12-06: Einstellungen je Einbindung (Fassung 5)
Entscheidung (Lino, nach dem Lesen von Fassung 4): Erkennungsmechanismen und IP-Listen sind je Einbindung einzeln einstellbar. Stufen: eingebaut, Dienst, Einbindung, je Feld vererbt.
Grund: Linos Wunsch nach dem Lesen von Fassung 4. Gestaltung (Modi aus/zählen/erschweren, Datei statt Oberfläche, kein Sperren durch Listen) ist Vorschlag; offen sind Entscheidungen 6 bis 11 in KONZEPT.md.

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
Entscheidung: Aufgabe gilt 5 Minuten. Bereiche: `fenster_s` 60 bis 3600, `erschweren_ab`/`ablehnen_ab` 1 bis 100000 (ablehnen nicht kleiner als erschweren), `zuschlag_bits` 1 bis 6, `ausnahme_ips` ohne `/0`. Eine vom Dienst nicht geladene Liste ist, wenn geerbt, `aus`; ein Fehler nur, wenn die Einbindung sie einschaltet.
Grund: Feste Bereiche verlangt Abschnitt 6; 3600 folgt aus „IP höchstens eine Stunde“, 6 aus der Obergrenze des Zuschlags.
