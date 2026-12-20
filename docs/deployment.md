# Torwache mit Docker betreiben

Du brauchst Docker mit Compose v2 oder neuer, Git und OpenSSL. Für Swarm brauchst du außerdem
einen Manager. Das Beispiel startet eine Website ohne externe Listenabfragen. Es veröffentlicht
keinen Port. Der Healthcheck im Image prüft alle zehn Sekunden `/healthz` auf Port 8080.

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

### Paket aus GHCR erst nach Freigabe

Erst wenn Lino zugestimmt hat und das Paket veröffentlicht ist, kannst du statt des lokalen Builds
einen veröffentlichten Tag wählen. Setze vor dem Start auf jedem Zielknoten beispielsweise
`export TORWACHE_IMAGE=ghcr.io/magicalwig34653/torwache:latest` und lade ihn mit
`docker pull "$TORWACHE_IMAGE"`. Für reproduzierbare Updates einen festen Versionsstand verwenden.
Bei einem privaten Paket brauchst du vorher Leserechte und `docker login ghcr.io`.

## Betriebsverzeichnis und eigene Schlüssel

Mit dem Branch `deploy` bekommst du nur die Startdateien. Alternativ kannst du aus dem Quellverzeichnis
`mkdir ../guard && cp deploy/stack.yml deploy/torwache.toml ../guard/` ausführen und danach
direkt mit `cd ../guard` weitermachen.

```sh
git clone --single-branch --branch deploy https://github.com/MagicalWig34653/torwache.git ../guard
cd ../guard
mkdir -m 700 secrets && (
  set -e
  umask 077
  openssl rand -hex 32 > secrets/torwache_key
  openssl rand -hex 32 > secrets/contact_secret
  chmod 444 secrets/torwache_key secrets/contact_secret
)
```

Die Dateien müssen für die Container-UID 10001 lesbar sein. Das private Verzeichnis schützt sie
auf dem Host. Nie in Git aufnehmen oder ins Log schreiben. Bewahre den Signaturschlüssel nur
bei Torwache auf. Der Formularserver braucht eine sichere Kopie von `contact_secret`.
Für den ersten Test kann `torwache.toml` unverändert bleiben. Danach `hosts` auf den eigenen
Website-Host ohne Schema und Pfad setzen und denselben öffentlichen `sitekey` wie im
[Widget](../README.md) verwenden. Für jede weitere Website ein eigenes Secret erzeugen und
in beiden Dateien eintragen.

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

## Updates und Netzwerk

- Ein lokales Volume unter `/var/lib/torwache` enthält verbrauchte Tokens und Listenkopien.
  Eine Replik beibehalten, den Knoten und den Projekt- bzw. Stacknamen beibehalten.
  Beim Update stoppt der alte Container zuerst. Der Dienst ist kurz unerreichbar.
  Für jede neue Version einen eigenen lokalen Tag bauen, `TORWACHE_IMAGE` auf diesen Tag
  exportieren und den Startbefehl wiederholen.
- Den TLS-Reverse-Proxy mit dem Standardnetz des Stacks verbinden und an `http://torwache:8080`
  weiterleiten. Nur die tatsächlichen Proxy-Adressen in `TORWACHE_PROXIES` exportieren.
  Der Proxy muss eingehende `X-Forwarded-For`-Werte ersetzen. Port 8081 bleibt intern.
- Für die eingebauten [Listenquellen](../README.md#ip-listen) die drei `TORWACHE_LIST_*`-Zeilen
  im Stack entfernen. Für eigene Quellen vor dem Start die entsprechenden HTTPS-Adressen exportieren.
