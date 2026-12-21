# Torwache mit Docker betreiben

Du brauchst Docker mit Compose v2 oder neuer, Git und OpenSSL. Für Swarm brauchst du außerdem
einen Manager. Das Beispiel startet eine Website ohne externe Listenabfragen. Es veröffentlicht
keinen Port. Der Healthcheck im Image prüft alle zehn Sekunden `/healthz` auf Port 8080.

Wenn du bereits den Branch `deploy` verwendest, beginne mit dem [veröffentlichten Paket](#veröffentlichtes-paket).

## Image lokal bauen

Im Quellverzeichnis von `main` für den eigenen Rechner bauen. Dafür brauchst du kein veröffentlichtes Torwache-Paket.

```sh
docker build -t torwache:local .
```

Für beide Plattformen zusammen brauchst du Buildx, einen Builder für beide Architekturen und
einen Docker-Image-Speicher mit containerd. Der folgende Befehl lädt das Ergebnis nur lokal.

```sh
docker buildx build --platform linux/amd64,linux/arm64 --load -t torwache:local .
DOCKER_DEFAULT_PLATFORM=linux/amd64 tests/container.sh
DOCKER_DEFAULT_PLATFORM=linux/arm64 tests/container.sh
```

Den Swarm-Test kannst du auf einem lokalen Testrechner mit `tests/swarm.sh` ausführen.
Er startet einen privilegierten Docker-in-Docker-Container in einem internen Netz und entfernt
ihn am Ende wieder. Der Docker-Host selbst tritt keinem Swarm bei.

## Veröffentlichtes Paket

Statt selbst zu bauen kannst du `ghcr.io/magicalwig34653/torwache` nehmen (amd64 und arm64, Tags
`:<kurzer sha>` und `:latest`). Setze vor dem Start auf jedem Zielknoten beispielsweise
`export TORWACHE_IMAGE=ghcr.io/magicalwig34653/torwache:latest` und lade ihn mit
`docker pull "$TORWACHE_IMAGE"`. Für reproduzierbare Updates den Tag mit dem kurzen sha verwenden.

## Betriebsverzeichnis und eigene Schlüssel

Falls du schon im Verzeichnis von `deploy` bist, überspringe das Klonen. Andernfalls:

```sh
git clone --single-branch --branch deploy https://github.com/MagicalWig34653/torwache.git ../guard
cd ../guard
```

Alternativ im Quellverzeichnis `deploy/branch/export.sh ../guard` ausführen und mit
`cd ../guard` wechseln. Im Betriebsverzeichnis einmalig die Schlüssel erzeugen:

```sh
mkdir -m 700 secrets && (
  set -e
  umask 077
  openssl rand -hex 32 > secrets/torwache_key
  openssl rand -hex 32 > secrets/admin_token
  openssl rand -hex 32 > secrets/contact_secret
  chmod 444 secrets/torwache_key secrets/admin_token secrets/contact_secret
)
```

Die Dateien müssen für die Container-UID 10001 lesbar sein. Das private Verzeichnis schützt sie
auf dem Host. Nie in Git aufnehmen oder ins Log schreiben. Bewahre den Signaturschlüssel nur
bei Torwache auf. Der Formularserver braucht eine sichere Kopie von `contact_secret`.
`admin_token` öffnet die Verwaltung und gehört nur dir. `torwache.toml` wird beim ersten Start einmal
in die Datenbank übernommen. Lass die Datei unverändert und stelle den Website-Host nach
dem Start wie [unten beschrieben](#website-nach-dem-test-ändern) ein. Im
[Widget](https://github.com/MagicalWig34653/torwache/blob/main/README.md#widget-und-wechsel-von-turnstile)
steht derselbe öffentliche `sitekey`. Die Meldung beim Neustart, dass die Datei ignoriert wird,
ist bei vorhandener Datenbank normal.

## Compose

Compose kann auf die Versionsangabe und die Swarm-Einstellungen hinweisen. Die Version
braucht der Swarm-Parser, Platzierung und Aktualisierungsreihenfolge gelten nur im Swarm.

```sh
docker compose -f stack.yml up -d --pull never --wait
docker compose -f stack.yml ps
docker compose -f stack.yml exec torwache wget -qO- http://127.0.0.1:8080/healthz
```

Docker zeigt `healthy`, die Antwort enthält `"contact":"ok"`. Bei Fehlern mit
`docker compose -f stack.yml logs torwache` Dateipfade, Rechte und Konfiguration prüfen.
Mit `docker compose -f stack.yml down` stoppen. Das Volume bleibt erhalten.

## Swarm

Auf dem Manager im Betriebsverzeichnis arbeiten. Für einen lokalen Ein-Knoten-Test bei Bedarf
zuerst `docker swarm init` ausführen. Genau einen Knoten markieren, auf dem das Image lokal
vorliegt. Hier ist es der Manager selbst.

```sh
docker node update --label-add torwache=true "$(docker info -f '{{.Swarm.NodeID}}')"
docker stack deploy --resolve-image never -c stack.yml guard
docker stack services guard
docker stack ps guard
```

Warte auf `1/1`. Auf dem markierten Knoten prüfen, ob der Container `healthy` meldet.

```sh
docker ps --filter label=com.docker.swarm.service.name=guard_torwache
docker service logs guard_torwache
```

Swarm übernimmt die Dateien beim Start als Secrets und Config. Für Änderungen neue Namen
unter `secrets` bzw. `configs` verwenden und im Dienst die bisherigen Zielpfade beibehalten.
Mit `docker stack rm guard` stoppen.

## Website nach dem Test ändern

Ersetze `forms.example.org` durch deinen Host ohne Schema und Pfad. Das Skript ersetzt die
Hostliste von `contact` über MCP direkt im Container. Es braucht keinen offenen Verwaltungsport.
Der neue Host gilt sofort. Die Datenbank und die Schlüssel bleiben erhalten.

Für Compose:

```sh
docker compose -f stack.yml exec -T torwache sh -s -- forms.example.org < set-host.sh
```

Für Swarm auf dem markierten Knoten im Betriebsverzeichnis:

```sh
id=$(docker ps -q --filter label=com.docker.swarm.service.name=guard_torwache --filter health=healthy)
docker exec -i "$id" sh -s -- forms.example.org < set-host.sh
docker exec "$id" wget -qO- http://127.0.0.1:8080/healthz
```

Erwartet werden `Saved contact host: forms.example.org` und bei der Gesundheitsprüfung
`"contact":"ok"`. Ist die ID leer, prüfe zuerst auf dem Manager mit `docker stack ps guard`,
wo der Dienst läuft.

Bei `failed to update config guard_settings` oder `only updates to Labels are allowed`
hat Swarm eine Änderung der Startdatei abgelehnt. Sichere deine Änderungen außerhalb des
Betriebsverzeichnisses. Wenn du das unveränderte Beispiel aus dem Branch `deploy` gestartet
hast, führe im selben Checkout auf dem Manager diese Befehle aus:

```sh
git restore -- torwache.toml
docker stack deploy --resolve-image never -c stack.yml guard
docker stack services guard
```

Bei einer Einrichtung ohne Git oder mit eigener Startdatei kopiere statt des ersten Befehls
die Originaldatei vom ersten Start zurück. Sobald der Dienst wieder `1/1` meldet, ändere
den Host mit `set-host.sh` wie oben beschrieben. Stack und Volume bleiben erhalten.

## Verwalten

Nach dem ersten Start ändert man Einbindungen über die [Verwaltungs-API oder MCP](https://github.com/MagicalWig34653/torwache/blob/main/README.md#verwaltung),
nicht mehr in der Datei. Sie hören nur im Container. Lesen geht direkt dort:

```sh
docker compose -f stack.yml exec torwache sh -c \
  'wget -qO- --header="Authorization: Bearer $(cat /run/secrets/admin_token)" http://127.0.0.1:8081/admin/v1/integrations'
```

Für eine weitere Website das Secret erzeugen, im Stack unter `secrets` eintragen (Datei und Dienst), neu starten
und die Einbindung mit `secret_file: /run/secrets/<name>` anlegen.

### Für Fortgeschrittene – Verwaltung aus einem anderen Container

Für den Hostwechsel mit `set-host.sh` und die Abfrage oben reicht die Standardeinstellung.
Lass sie bestehen, wenn du keinen externen Verwaltungszugang brauchst.

Ein Beispiel für einen getrennten Zugang ist ein interner Reverse-Proxy, den nur dein
Administrationsteam über ein VPN erreicht. Sichere ihn mit TLS und einer Anmeldung ab.
Erst dann setze vor dem Stack-Start `export TORWACHE_ADMIN_ADDRESS=0.0.0.0:8081`.
Damit können alle Container im selben Netz den Verwaltungsport erreichen. Verbinde daher
nur vertrauenswürdige Dienste mit diesem Netz. Leite den Verwaltungszugang am internen Proxy
an `http://torwache:8081` weiter. Das Admin-Token bleibt erforderlich. Veröffentliche
Port 8081 weder am Host noch über den öffentlichen Website-Proxy.

## Updates und Netzwerk

- Ein lokales Volume unter `/var/lib/torwache` enthält die Datenbank (Einbindungen, verbrauchte Tokens,
  Zahlen) und Listenkopien. Für eine Sicherung den Dienst stoppen und das Volume kopieren.
  Eine Replik beibehalten, den Knoten und den Projekt- bzw. Stacknamen beibehalten.
  Beim Update stoppt der alte Container zuerst. Der Dienst ist kurz unerreichbar.
  Für jede neue Version einen eigenen lokalen Tag bauen, `TORWACHE_IMAGE` auf diesen Tag
  exportieren und den Startbefehl wiederholen.
- Den TLS-Reverse-Proxy mit dem Standardnetz des Stacks verbinden und an `http://torwache:8080`
  weiterleiten. Nur die tatsächlichen Proxy-Adressen in `TORWACHE_PROXIES` exportieren.
  Der Proxy muss eingehende `X-Forwarded-For`-Werte ersetzen. Den Verwaltungsport 8081 nicht öffentlich weiterleiten.
  Fehlt der Proxy dort, sieht der Dienst nur dessen Adresse, und alle Besucher teilen sich eine Rate. Darauf weist
  eine Warnung im Log hin (höchstens einmal pro Stunde): „X-Forwarded-For from 172.18.0.5 is ignored. Is this the
  reverse proxy, and is it listed in TORWACHE_PROXIES?“ Sie nennt nur Adressen aus dem eigenen Netz, nie eine
  Besucheradresse. Trage dann die genannte Adresse oder ihr Netz ein und starte den Dienst neu.
- Für die eingebauten [Listenquellen](https://github.com/MagicalWig34653/torwache/blob/main/README.md#ip-listen) die drei `TORWACHE_LIST_*`-Zeilen
  im Stack entfernen. Für eigene Quellen vor dem Start die entsprechenden HTTPS-Adressen exportieren.
