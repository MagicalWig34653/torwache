# Torwache betreiben

Dieser Branch enthält nur die Betriebsdateien. Du brauchst Docker und Git.

**Neu:**

```sh
git clone --depth 1 --single-branch --branch deploy https://github.com/MagicalWig34653/torwache.git torwache
cd torwache
./setup.sh --host www.example.org
```

**Auf einem Swarm:** `deploy/swarm/setup.sh` ([Betrieb](docs/BETRIEB.md)).

**Aktualisieren:** `./update.sh` &nbsp; **Prüfen:** `./healthcheck.sh` &nbsp; **Sichern:** `./backup.sh`

**Schon von Hand gestartet?** Einmal `git pull --ff-only`, dann `./update.sh` (nicht `setup.sh`).

Alle Schritte, Rückweg und Umzug: [Anleitung](docs/deployment.md), Swarm: [Betrieb](docs/BETRIEB.md). Änderungen kommen aus
[main](https://github.com/MagicalWig34653/torwache/tree/main).
