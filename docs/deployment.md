# Torwache mit Docker betreiben

Du brauchst Docker mit Compose v2 oder neuer (oder einen Swarm-Manager) und Git. Alles andere machen
die Skripte im Betriebsordner:

| Befehl | Wofür |
| --- | --- |
| `./setup.sh` | einmal: Schlüssel, Website-Adresse, Start, Prüfung |
| `./update.sh` | neue Version holen, sichern, ersetzen, prüfen |
| `./healthcheck.sh` | läuft alles? |
| `./backup.sh` / `./restore.sh` | sichern und zurückspielen |

Jedes Skript erklärt seine Optionen mit `--help`.

## Neu einrichten

1. Leeren Ordner füllen (nur der Branch `deploy`, ohne Geschichte):

   ```sh
   git clone --depth 1 --single-branch --branch deploy https://github.com/MagicalWig34653/torwache.git torwache
   cd torwache
   ```

2. Einrichten. Als Adresse nur den Namen der Website mit dem Formular angeben, ohne `https://`:

   ```sh
   ./setup.sh --host www.example.org
   ```

   Für Swarm `--mode swarm` dazu (vorher bei einem einzelnen Server `docker swarm init`).
   Am Ende steht `Website contact: in Ordnung`.

3. Den TLS-Reverse-Proxy mit dem Netz des Stacks verbinden und auf `http://torwache:8080` leiten. Seine
   Adresse oder sein Netz als `TORWACHE_PROXIES=…` in `.env` eintragen, dann `./update.sh --redeploy`.
4. Im Formular den öffentlichen `sitekey` `sk_contact_0001` verwenden (siehe
   [Widget](https://github.com/MagicalWig34653/torwache/blob/main/README.md#widget-und-wechsel-von-turnstile)).
5. Dem Formularserver eine Kopie von `secrets/contact_secret` sicher übergeben.

Im Ordner liegen danach `.env` (Betriebsart, Image-Stand, Proxy), `secrets/` (drei Schlüssel) und
`settings.local.toml` (die Startwerte der Website). Git kennt diese Dateien nicht, `update.sh` rührt sie
beim Holen nicht an. `secrets/torwache_key` und `secrets/admin_token` gehören nur dir.

Bei eigenen `docker compose`-Befehlen meldet Compose, dass `version` veraltet ist und die `deploy`-Angaben nur im Swarm gelten. Beides ist
so gewollt, weil derselbe Stack für Swarm gilt.

## Aktualisieren

```sh
./update.sh --dry-run   # nur ansehen
./update.sh
```

`update.sh` macht der Reihe nach:

1. Den aktuellen Stand des Branches `deploy` holen (nur diesen, ohne Geschichte) und zeigen, was sich an den
   Betriebsdateien ändert. Hat sich ein Skript geändert, startet es sich einmal neu.
2. Das Image laden, nachfragen, sichern, den Dienst ersetzen und die Gesundheit prüfen. Der Dienst ist dabei
   kurz nicht erreichbar.

| Option | Wirkung |
| --- | --- |
| `--tag 6ca3f8d` | bestimmter Stand statt `latest` |
| `--rollback` | zurück auf das vorige Image |
| `--redeploy` | gleichen Stand mit den Werten aus `.env` neu starten |
| `--skip-backup` | ohne Sicherung |
| `--yes` | nicht nachfragen |
| `--no-pull` | lokal gebautes Image verwenden |

`--rollback` und `--redeploy` gehen auch, wenn GitHub nicht erreichbar ist.

**Eigene Änderungen an Betriebsdateien** bleiben erhalten, solange sie zum neuen Stand passen. Passen sie
nicht, hält `update.sh` an, nennt die Dateien und ändert nichts. Dann die Änderung ansehen (`git diff`),
anderswo merken, `git checkout -- <Datei>` und erneut ausführen. Eigene Compose-Zusätze gehören in
`stack.override.yml`, die nie angefasst wird.

Der Git-Ordner wird dabei auf den aktuellen Stand verkleinert, und `update.sh` nennt die Größe vorher und
nachher. Liegen darin eigene Commits, Stashes, Worktrees oder weitere Remotes, bleibt er, wie er ist, und
das Skript sagt, was es gefunden hat.

## Vom bisherigen Stand umsteigen

Wer Torwache schon von Hand gestartet hat (`docker compose … up` oder `docker stack deploy`), holt die
Skripte einmal selbst und lässt `update.sh` den laufenden Dienst übernehmen. Schlüssel, Daten und
eingestellte Adresse bleiben.

```sh
cd ../guard            # der bisherige Betriebsordner
git pull --ff-only
./update.sh --dry-run
./update.sh
```

Nicht `./setup.sh` verwenden. Ein alter, voller Klon mit ausgechecktem `main` wird vorher mit
`git checkout deploy` umgestellt.

Meldet Swarm `only updates to Labels are allowed`, wurde `torwache.toml` nach dem ersten Start geändert.
Dann `git show HEAD:torwache.toml > settings.local.toml` und `./update.sh --redeploy`; die Adresse ändert
man [über die Verwaltung](#website-ändern).

## Sicherung und Rücksicherung

```sh
./backup.sh
./restore.sh backups/torwache-JJJJMMTT-HHMMSS
```

`backup.sh` hält den Dienst für wenige Sekunden an und legt Datenbank, Schlüssel und eigene Einstellungen
nach `backups/` (die letzten 14 bleiben). `update.sh` tut das vor jedem Ersetzen selbst. Eine Sicherung
enthält die Schlüssel: so behandeln wie `secrets/` und zusätzlich auf einen anderen Rechner kopieren.

`restore.sh` ersetzt die Datenbank durch den Stand der Sicherung (der jetzige wird vorher gesichert).
Vorhandene Schlüssel überschreibt es nie.

**Neuer Server:** wie oben klonen, den Sicherungsordner hinkopieren und
`./setup.sh --restore <Sicherungsordner>` ausführen.

## Gesundheit prüfen

```sh
./healthcheck.sh             # Rückgabe 0 = in Ordnung
./healthcheck.sh --details   # dazu die Einstellungen aus der Verwaltung
```

Docker prüft den Container außerdem alle zehn Sekunden über `/healthz`. Bei Problemen helfen
`docker compose -f stack.yml logs torwache` bzw. `docker service logs guard_torwache`.

## Website ändern

`www.example.org` durch den neuen Namen ersetzen. Der neue Host gilt sofort.

```sh
docker compose -f stack.yml exec -T torwache sh -s -- www.example.org < set-host.sh
```

Im Swarm auf dem Knoten, der den Dienst trägt:

```sh
id=$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache --filter health=healthy)
docker exec -i "$id" sh -s -- www.example.org < set-host.sh
```

Weitere Einstellungen ändert man über die
[Verwaltungs-API oder MCP](https://github.com/MagicalWig34653/torwache/blob/main/README.md#verwaltung),
nicht in `torwache.toml` oder `settings.local.toml`: Diese Datei liest nur eine neue Datenbank. Für eine
weitere Website das Secret als Datei in `secrets/` anlegen, in `stack.override.yml` unter `secrets`
eintragen (Datei und Dienst), `./update.sh --redeploy` und die Einbindung mit
`secret_file: /run/secrets/<name>` anlegen.

## Swarm

Die Skripte laufen auf einem Manager, der zugleich den Dienst trägt: `setup.sh` gibt ihm das Label
`torwache=true`, weil das Datenvolume auf genau diesem Knoten liegt. Der Stack heißt `guard`
(`--stack` bei `setup.sh`). Swarm übernimmt Schlüssel und Startdatei als Secrets und Config und lässt sie
nicht ändern; ein neuer Schlüssel braucht einen neuen Namen unter `secrets`.

## Netzwerk und IP-Listen

- Der Stack veröffentlicht keinen Port. Fehlt der Proxy in `TORWACHE_PROXIES`, sieht der Dienst nur dessen
  Adresse, und alle Besucher teilen sich eine Rate. Darauf weist eine Warnung im Log hin („X-Forwarded-For
  from 172.18.0.5 is ignored …“). Der Proxy muss eingehende `X-Forwarded-For`-Werte ersetzen.
- Die drei [IP-Listen](https://github.com/MagicalWig34653/torwache/blob/main/README.md#ip-listen) sind im
  Stack abgeschaltet. Eigene Quellen als `TORWACHE_LIST_…=https://…` in `.env` eintragen.
- Die Verwaltung (Port 8081) hört nur im Container. Wer sie aus einem anderen Container braucht, setzt
  `TORWACHE_ADMIN_ADDRESS=0.0.0.0:8081` in `.env` und schützt den Zugang mit TLS und Anmeldung. Port 8081
  nie am Host oder über den öffentlichen Proxy freigeben.

## Image selbst bauen (für Entwickler)

Fertige Images liegen in `ghcr.io/magicalwig34653/torwache` (amd64 und arm64, Tags `:<kurzer sha>` und
`:latest`). Selbst bauen im Quellverzeichnis von `main`:

```sh
docker build -t torwache:local .
```

Für beide Plattformen (Buildx und ein Image-Speicher mit containerd):

```sh
docker buildx build --platform linux/amd64,linux/arm64 --load -t torwache:local .
DOCKER_DEFAULT_PLATFORM=linux/amd64 tests/container.sh
DOCKER_DEFAULT_PLATFORM=linux/arm64 tests/container.sh
```

Die Skripte prüfen `tests/operations.sh` (Compose) und `tests/swarm.sh` (privilegierter
Docker-in-Docker-Container; der Docker-Host selbst tritt keinem Swarm bei). Ein Betriebsordner aus dem
Arbeitsstand entsteht mit `deploy/branch/export.sh ../guard`; mit
`TORWACHE_IMAGE_REPO=torwache ./setup.sh --tag local --no-pull …` nutzt er das lokale Image.
