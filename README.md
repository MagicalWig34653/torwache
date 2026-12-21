# Torwache betreiben

Dieser Branch enthält nur die Betriebsdateien. Du brauchst Docker und Git.

**Neu:**

```sh
git clone --depth 1 --single-branch --branch deploy https://github.com/MagicalWig34653/torwache.git torwache
cd torwache
./setup.sh --host www.example.org
```

**Aktualisieren:** `./update.sh` &nbsp; **Prüfen:** `./healthcheck.sh` &nbsp; **Sichern:** `./backup.sh`

**Schon von Hand gestartet?** Einmal `git pull --ff-only`, dann `./update.sh` (nicht `setup.sh`).

Alle Schritte, Rückweg, Swarm und Umzug: [Anleitung](docs/deployment.md). Änderungen kommen aus
[main](https://github.com/MagicalWig34653/torwache/tree/main).
