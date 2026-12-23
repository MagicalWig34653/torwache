# Betrieb auf Docker Swarm

So wie jedes Server-Projekt (Vorlage Todolino). Compose und die übrigen Skripte: [deployment.md](deployment.md).
Alle Befehle im Betriebs-Checkout (Branch `deploy`).

## Einrichten

```sh
git clone --depth 1 --single-branch --branch deploy https://github.com/MagicalWig34653/torwache.git torwache
cd torwache
deploy/swarm/setup.sh
```

Der Assistent fragt Stack-Name, Image-Tag, die Website mit dem Formular, den Port, den Reverse Proxy und die eigene
Adresse, legt `.env` (Modus 600), `settings.local.toml` und die drei Swarm-Secrets an, rollt aus und prüft.
`CONTACT_SECRET` (für den Formular-Server) und `ADMIN_TOKEN` (Verwaltung) zeigt er **einmal**. Braucht `bash`, `curl`,
`openssl` (`bash` und `curl` auch zum Aktualisieren); das Menü der Einstellungen zusätzlich `whiptail`.

Ohne Rückfragen: `deploy/swarm/setup.sh --non-interactive --answers-file antworten`, mit mindestens `HOST=www.example.org`.

## Netz

Ist `TORWACHE_PORT` gesetzt, ist der Dienst auf diesem Port des Knotens erreichbar (Host-Modus, alle Schnittstellen):
den Port per Firewall auf den Reverse Proxy beschränken und dessen Adresse als `TORWACHE_PROXIES` eintragen. Ohne
`TORWACHE_PORT` hängt der Proxy im Stack-Netz (`<stack>_default`). TLS endet im Proxy.

Die Verwaltungsseite (Frage nach ihrer Adresse beim Einrichten) erreicht der Proxy im Stack-Netz auf `torwache:8081`;
Passkey und Einrichtungslink erklärt [Verwaltungsseite öffnen](deployment.md#verwaltungsseite-öffnen).

## Ändern, aktualisieren, zurück

```sh
deploy/swarm/settings.sh                      # Menü; auch --list, --set KEY=WERT, --secret ADMIN_TOKEN, --check
deploy/swarm/update.sh                        # neuestes sha-Tag, mit Sicherung
deploy/swarm/update.sh --tag sha-1234567      # bestimmter Stand
deploy/swarm/update.sh --rollback             # voriger Stand
```

Genau eine Instanz läuft (SQLite auf dem Knoten mit dem Label `torwache=true`); beim Aktualisieren ist sie kurz weg.

## Sichern und zurückholen

`./backup.sh` sichert Daten, Schlüssel und Einstellungen nach `backups/`, `./restore.sh <Ordner>` holt sie zurück.
Die Sicherung enthält die Schlüssel: außerhalb des Servers und geschützt aufbewahren. Umzug auf einen neuen Server:
Sicherung mitnehmen, `secrets/`, `.env` und `settings.local.toml` daraus in den Checkout legen, `deploy/swarm/setup.sh`,
dann `./restore.sh <Ordner>`.

## Images

`ghcr.io/magicalwig34653/torwache` für amd64 und arm64: `latest` (main), `sha-<commit>`, bei Versions-Tags `x.y.z`
und `x.y`. Gebaut und nach den Container-Tests gepusht von `.github/workflows/publish.yml`.
