# Torwache starten

Im Verzeichnis dieses Branches das öffentliche Image laden und die [eigenen Schlüssel anlegen](docs/deployment.md#betriebsverzeichnis-und-eigene-schlüssel).
Dann mit Compose starten oder der [Swarm-Anleitung](docs/deployment.md#swarm) folgen.

```sh
export TORWACHE_IMAGE=ghcr.io/magicalwig34653/torwache:latest
docker pull "$TORWACHE_IMAGE"
docker compose -f stack.yml up -d --pull never --wait
```

[Gesundheit prüfen](docs/deployment.md#compose) und [Website einrichten](docs/deployment.md#website-nach-dem-test-ändern).
Dieser Branch enthält nur Betriebsdateien. Änderungen kommen aus
[main](https://github.com/MagicalWig34653/torwache/tree/main). Mit `git pull --ff-only` nachziehen.
