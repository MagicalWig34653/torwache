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

   Auf einem Swarm stattdessen `deploy/swarm/setup.sh` wie bei jedem Server-Projekt ([Betrieb auf Docker Swarm](BETRIEB.md)).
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
so gewollt und harmlos.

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

Hat das neue Image die Datenbank umgebaut, startet das alte nach `--rollback` nicht („written by a newer
version“). Dann nennt `update.sh` die Sicherung von vor dem Update: `./restore.sh <Ordner>` holt diesen
Stand zurück, Änderungen seit dem Update gehen dabei verloren.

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

Nicht `./setup.sh` verwenden. Ein alter, voller Klon mit ausgechecktem `main` wird stattdessen so
umgestellt (`git checkout deploy` bricht dort ab, weil es auch einen Ordner `deploy/` gibt):

```sh
git fetch origin
git switch deploy
git pull --ff-only
./update.sh
```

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

Einrichten, Einstellungen, Aktualisieren und Images stehen in [Betrieb auf Docker Swarm](BETRIEB.md). Ein früher
eingerichteter Stack (`guard`) bleibt: `./update.sh` übernimmt ihn mit seinen Schlüsseln, Daten und seinem Netz.

## Netzwerk und IP-Listen

- Der Stack veröffentlicht keinen Port, außer `TORWACHE_PORT` ist gesetzt (nur Swarm). Fehlt der Proxy in `TORWACHE_PROXIES`, sieht der Dienst nur dessen
  Adresse, und alle Besucher teilen sich eine Rate. Darauf weist eine Warnung im Log hin („X-Forwarded-For
  from 172.18.0.5 is ignored …“). Der Proxy muss eingehende `X-Forwarded-For`-Werte ersetzen.
- Die drei [IP-Listen](https://github.com/MagicalWig34653/torwache/blob/main/README.md#ip-listen) sind im
  Stack abgeschaltet. Eigene Quellen als `TORWACHE_LIST_…=https://…` in `.env` eintragen.
- Die Verwaltung (Port 8081) hört nur im Container und wird nie am Host freigegeben.

## Verwaltungsseite öffnen

Beim Einrichten gleich mitgeben, dann ist nichts von Hand zu ändern:

```sh
./setup.sh --host www.example.org --admin-url https://verwaltung.example.org --public-url https://check.example.org
```

Auf einem Swarm fragt `deploy/swarm/setup.sh` nach beiden Adressen. Der Reverse Proxy muss dafür im Netz des Stacks
(`torwache_default`) hängen, denn Port 8081 wird am Knoten nie geöffnet.

Nachträglich in `.env` eintragen, dann `./update.sh --redeploy`:

```sh
TORWACHE_ADMIN_ADDRESS=0.0.0.0:8081
TORWACHE_ADMIN_ORIGIN=https://verwaltung.example.org   # genau die Adresse im Browser
TORWACHE_PUBLIC_URL=https://check.example.org          # steht in der Einbau-Anleitung
```

Im Proxy eine **eigene** Adresse mit HTTPS auf `torwache:8081` legen, am besten nur aus dem eigenen Netz oder VPN
erreichbar. Nie denselben Namen wie den öffentlichen Dienst verwenden. Der erste Einrichtungslink steht im Log
(`docker compose logs torwache`, gültig 15 Minuten; Neustart macht einen neuen). Ohne `TORWACHE_ADMIN_ORIGIN` ist
die Oberfläche aus.
Im Swarm heißt der Befehl für das Log `docker service logs torwache_torwache` (`<Stack-Name>_torwache`; vor dem
23.12.2026 eingerichtete Stacks heißen meist `guard`).

## Passkey verloren

Wer auf der Maschine des Dienstes einen Befehl ausführen kann, macht einen neuen Einrichtungslink (15 Minuten,
einmal). Im Swarm auf dem Server, auf dem der Dienst läuft (`torwache` ist der Stack-Name, bei älteren Stacks
meist `guard`):

```sh
docker exec "$(docker ps -q --filter label=com.docker.swarm.service.name=torwache_torwache)" torwache recovery-link
```

Mit Compose, im Betriebsordner:

```sh
docker compose -f stack.yml exec torwache torwache recovery-link
```

Den Link im Browser öffnen, den bisherigen Namen eingeben, den neuen Passkey einrichten und den verlorenen unter „Zugänge“
entfernen. Mit einem anderen Namen entsteht ein zweiter Zugang.

## Image selbst bauen (für Entwickler)

Fertige Images liegen in `ghcr.io/magicalwig34653/torwache` (amd64 und arm64, Tags `:latest`, `:sha-<commit>` und bei
Versionen `:x.y.z`). Selbst bauen im Quellverzeichnis von `main`:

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

## Eigene Domain (extern erreichbar)

Torwache kann unter der Adresse eines Betreibers oder Kunden laufen, zum Beispiel `check.kunde.example`.
Der Besucher sieht dann nur diese Adresse. Das TLS-Zertifikat macht der Reverse-Proxy davor, nicht Torwache.

### 1. Server-Adresse bekanntgeben

Der Dienst muss wissen, worauf die DNS-Einträge zeigen sollen. Trage in die Datei `.env` im Betriebsordner
(neben `stack.yml`) mindestens eine der ersten beiden Zeilen ein (bei der Einrichtung geht das mit
`./setup.sh --public-host …` oder `--public-ips …`):

```sh
TORWACHE_PUBLIC_HOST=torwache.example.org
TORWACHE_PUBLIC_IPS=203.0.113.10,2001:db8::10
# optional, sonst der Name-Server des Systems:
TORWACHE_DNS_SERVER=192.0.2.53
```

- `TORWACHE_PUBLIC_HOST`: der Name deines Servers, auf den ein CNAME zeigen darf. Unter diesem Namen antwortet der
  Server immer, auch wenn Domains eingetragen sind.
- `TORWACHE_PUBLIC_IPS`: die öffentlichen Adressen des Servers, mit Komma getrennt, IPv4 und IPv6. Hat der Server
  keine IPv6-Adresse, nur IPv4 eintragen.

Danach `./update.sh --redeploy`, damit der Dienst die Werte bekommt. Kontrolle: `GET /admin/v1/domains` zeigt unter
`server` den eingestellten Namen und die Adressen. Ohne beide Werte besteht keine Domain die Prüfung.

### 2. Domain eintragen und DNS einrichten

Über die Verwaltungs-API oder MCP (`add_domain`):

```sh
curl -X PUT -H "Authorization: Bearer $TOKEN" http://127.0.0.1:8081/admin/v1/domains/check.kunde.example
```

Die Antwort nennt unter `dns_records`, was beim DNS-Anbieter anzulegen ist:

- **Bevorzugt ein CNAME**: `check.kunde.example  CNAME  torwache.example.org`. Ändert sich die Server-Adresse,
  ändert nur der Betreiber den Eintrag seines Servernamens.
- **Oder A und AAAA** direkt auf die Adressen des Servers. Für eine Hauptdomain ohne Unterdomain (`kunde.example`)
  ist kein CNAME erlaubt, dort geht nur A/AAAA.
- Gibt es einen AAAA-Eintrag, muss er auf **diesen** Server zeigen. Eine abweichende IPv6-Adresse führt
  Besucher mit IPv6 zu einem anderen Server und gilt deshalb als Fehler. Ohne AAAA-Eintrag ist alles in Ordnung.

### 3. Prüfen

`POST /admin/v1/domains/check.kunde.example/check` oder MCP `check_domain`. Die Antwort sagt in Klartext
(`status_text`), ob die Domain **aktiv** ist oder was abweicht (nicht gefunden, CNAME-Kreis, falsche IPv4, abweichende
IPv6, DNS-Server nicht erreichbar). Erst nach bestandener Prüfung bedient Torwache die Domain. Eine spätere Prüfung, die
nicht mehr besteht, schaltet sie wieder ab. DNS-Änderungen brauchen manchmal einige Minuten: dann erneut prüfen.

**Wichtig:** Sobald mindestens eine Domain eingetragen ist (auch ungeprüft), antworten Widget-Skript und Browser-Wege (`/turnstile/v0/api.js`,
`/v1/challenge`, `/v1/solve`) nur noch unter aktiven Domains (sonst `421`). `/healthz`, `/v1/verify` und `siteverify`
hängen nicht am Host-Namen, die Aufrufe der Server der Gastsysteme laufen also weiter. Der Servername aus
`TORWACHE_PUBLIC_HOST` antwortet immer. Lädt ein Formular das Widget unter einer anderen bisherigen Adresse, trage
diese ebenfalls ein und prüfe sie, sonst fällt das Formular aus, bis das erledigt ist. Entfernst du alle Domains, gilt
wieder alles wie vorher. Die Antwort beim Eintragen nennt das im Feld `notice`.
Stört der DNS-Server nur kurz, bleibt eine aktive Domain aktiv; die Antwort sagt, dass die Prüfung nicht abgeschlossen werden konnte. Das gilt auch, wenn nur eine einzelne Abfrage scheitert (A oder AAAA). Scheitert eine Abfrage zur Domain selbst, wird nichts beurteilt: Die Domain bleibt, wie sie war, auch wenn die andere Antwort falsch wäre. Scheitert eine Abfrage zum Servernamen, wird die Domain nur abgeschaltet, wenn ein Eintrag trotzdem nachweislich falsch ist oder fehlt; eine noch nicht aktive Domain wird nicht aktiv, solange sich etwas nicht beurteilen lässt. Ohne eingetragene Domain
bleibt alles wie bisher. `GET /admin/v1/integrations/<name>/embed?domain=check.kunde.example` oder MCP
`get_embed_code` liefert den Einbau-Code mit der gewählten Domain.

### 4. Reverse-Proxy (Zoraxy) und TLS

1. In Zoraxy unter *HTTP Proxy* einen neuen Proxy-Host anlegen: Domain `check.kunde.example`, Ziel
   `torwache:8080` (bzw. `http://<Server>:8080`), Ziel-Protokoll HTTP.
2. TLS: in Zoraxy für diese Domain ein Zertifikat holen (Let's Encrypt, HTTP-Challenge verlangt, dass die Domain
   schon auf den Server zeigt, also erst DNS, dann Zertifikat) und HTTPS erzwingen.
3. Der Proxy muss den `Host`-Header unverändert weitergeben (Standard) und `X-Forwarded-For` mit der echten
   Besucheradresse setzen, eingehende Werte also ersetzen.
4. Port 8081 (Verwaltung) nie unter dieser Domain veröffentlichen, siehe [Verwaltungsseite öffnen](#verwaltungsseite-öffnen).

### 5. Echte Besucheradresse (auch IPv6)

Trage in `TORWACHE_PROXIES` die Adresse oder das Netz ein, **von dem aus der Proxy den Dienst anspricht**
(z. B. das Docker-Netz `172.18.0.0/16` oder bei IPv6 `fd00::/8`), nicht die Adressen der Besucher. Besucher mit IPv6
kommen als `X-Forwarded-For: 2001:db8:aa::5` an und werden einzeln gezählt, auch wenn der Proxy selbst über IPv4
spricht. Erscheint im Log die Warnung „X-Forwarded-For from … is ignored“, fehlt der Proxy in der Liste.
Prüfen: zwei Besucher mit verschiedenen Adressen dürfen sich keine Rate teilen.
