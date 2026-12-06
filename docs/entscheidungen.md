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
