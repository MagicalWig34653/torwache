//! `torwache` startet den Dienst; `pruefe` und `zeige` ändern nichts.

use std::future::IntoFuture;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use dienst::http::{self, jetzt_ms};
use dienst::ip_lists::{self, Source};
use dienst::zeige::zeige;
use dienst::{Dienst, Pfade, pruefe_datei, systemfehler};
use pruefung::einstellungen::{IpListe, Netz};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;

const HILFE: &str = "\
torwache                               Dienst starten
torwache pruefe <datei>                Konfigurationsdatei samt Secrets prüfen
torwache zeige <einbindung> [datei]    Werte einer Einbindung mit Herkunft

SIGHUP lädt die Konfigurationsdatei neu, SIGTERM beendet den Dienst.
Umgebung: TORWACHE_ADRESSE, TORWACHE_ZAEHLER_ADRESSE, TORWACHE_KONFIG,
TORWACHE_SCHLUESSEL_DATEI, TORWACHE_VERBRAUCH_DATEI, TORWACHE_PROXYS,
TORWACHE_LIST_DIR, TORWACHE_LIST_TOR, TORWACHE_LIST_SPAMHAUS_DROP, TORWACHE_LIST_RECHENZENTREN";

fn umgebung(name: &str, sonst: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| sonst.into())
}

fn konfig_pfad() -> PathBuf {
    umgebung("TORWACHE_KONFIG", "/etc/torwache/torwache.toml").into()
}

fn list_sources() -> Result<Vec<Source>, String> {
    ip_lists::sources(|name| std::env::var(name).ok())
}

/// The lists the service would load: `pruefe` and `zeige` apply the same rules as the start.
fn loaded_lists() -> Result<Vec<IpListe>, String> {
    Ok(list_sources()?.iter().map(|s| s.list).collect())
}

fn show_integration(datei: &Path, name: &str) -> Result<(), String> {
    zeige(datei, name, &loaded_lists()?).map(|t| print!("{t}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ergebnis = match args[..] {
        [] => starte(),
        ["pruefe", datei] => loaded_lists()
            .and_then(|lists| pruefe_datei(Path::new(datei), &lists))
            .map(|namen| println!("{datei} ist in Ordnung: {}", namen.join(", "))),
        ["zeige", name] => show_integration(&konfig_pfad(), name),
        ["zeige", name, datei] => show_integration(Path::new(datei), name),
        _ => Err(HILFE.into()),
    };
    match ergebnis {
        Ok(()) => ExitCode::SUCCESS,
        Err(fehler) => {
            eprintln!("{fehler}");
            ExitCode::FAILURE
        }
    }
}

fn warne(dienst: &Dienst) {
    for warnung in dienst.warnungen() {
        eprintln!("{warnung}");
    }
}

async fn lausche(adresse: &str) -> Result<(TcpListener, SocketAddr), String> {
    let fehler = |f| format!("{adresse}: {}", systemfehler(&f));
    let l = TcpListener::bind(adresse).await.map_err(fehler)?;
    let wirklich = l.local_addr().map_err(fehler)?;
    Ok((l, wirklich))
}

async fn bis_stopp(mut stopp: watch::Receiver<bool>) {
    let _ = stopp.wait_for(|s| *s).await;
}

#[tokio::main]
async fn starte() -> Result<(), String> {
    let proxys = umgebung("TORWACHE_PROXYS", "");
    let proxys = proxys
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| Netz::lies(p).ok_or_else(|| format!("TORWACHE_PROXYS: „{p}“ ist kein Netz")))
        .collect::<Result<Vec<_>, _>>()?;
    let pfade = Pfade {
        konfig: konfig_pfad(),
        schluessel: umgebung(
            "TORWACHE_SCHLUESSEL_DATEI",
            "/run/secrets/torwache_schluessel",
        )
        .into(),
        verbrauch: umgebung("TORWACHE_VERBRAUCH_DATEI", "/var/lib/torwache/verbrauch").into(),
        lists: umgebung("TORWACHE_LIST_DIR", "/var/lib/torwache/lists").into(),
    };
    if !pfade.verbrauch.exists() {
        eprintln!("Keine Verbrauchsdatei: Aufgaben von vor diesem Start werden abgelehnt.");
    }
    let sources = list_sources()?;
    let loaded: Vec<IpListe> = sources.iter().map(|s| s.list).collect();
    let dienst = Arc::new(Dienst::start(pfade, &loaded, jetzt_ms())?);
    warne(&dienst);

    let horche = |art| signal(art).map_err(|f| format!("Signal: {f}"));
    let mut term = horche(SignalKind::terminate())?;
    let mut abbruch = horche(SignalKind::interrupt())?;
    let mut neu_laden = horche(SignalKind::hangup())?;

    let (api, api_adresse) = lausche(&umgebung("TORWACHE_ADRESSE", "0.0.0.0:8080")).await?;
    let (zaehler, zaehler_adresse) =
        lausche(&umgebung("TORWACHE_ZAEHLER_ADRESSE", "127.0.0.1:8081")).await?;

    let (stoppe, stopp) = watch::channel(false);
    let router = http::api(dienst.clone(), proxys);
    let api = axum::serve(
        api,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(bis_stopp(stopp.clone()));
    let zaehler = axum::serve(zaehler, http::zaehler(dienst.clone()))
        .with_graceful_shutdown(bis_stopp(stopp));
    let server = tokio::spawn(async { tokio::join!(api.into_future(), zaehler.into_future()) });
    eprintln!("torwache lauscht auf {api_adresse}, Zähler auf {zaehler_adresse}");

    ip_lists::keep_fresh(dienst.clone(), sources);

    let mut takt = tokio::time::interval(Duration::from_secs(10));
    loop {
        tokio::select! {
            _ = term.recv() => break,
            _ = abbruch.recv() => break,
            _ = neu_laden.recv() => match dienst.lade_neu() {
                Ok(()) => {
                    eprintln!("Einstellungen neu geladen");
                    warne(&dienst);
                }
                Err(f) => eprintln!(
                    "Neuladen fehlgeschlagen, die bisherigen Einstellungen gelten weiter: {f}"
                ),
            },
            _ = takt.tick() => dienst.raeume(jetzt_ms()),
        }
    }
    // laufende Anfragen zu Ende bringen, aber nicht ewig warten
    let _ = stoppe.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(10), server).await;
    Ok(())
}
