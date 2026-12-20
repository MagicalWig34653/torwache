//! `torwache` starts the service; `check` and `show` change nothing.

use std::future::IntoFuture;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use service::http::{self, now_ms};
use service::ip_lists::{self, Source};
use service::show::show;
use service::{Paths, Service, check_file, system_error};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;
use verification::settings::{IpList, Network};

const HELP: &str = "\
torwache                              start the service
torwache check <file>                 check the configuration file including the secrets
torwache show <integration> [file]    values of an integration and where they come from

SIGHUP reloads the configuration file, SIGTERM stops the service.
Environment: TORWACHE_ADDRESS, TORWACHE_COUNTERS_ADDRESS, TORWACHE_CONFIG,
TORWACHE_KEY_FILE, TORWACHE_USED_FILE, TORWACHE_PROXIES,
TORWACHE_LIST_DIR, TORWACHE_LIST_TOR, TORWACHE_LIST_SPAMHAUS_DROP, TORWACHE_LIST_DATACENTER";

fn env_or(name: &str, fallback: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| fallback.into())
}

fn config_path() -> PathBuf {
    env_or("TORWACHE_CONFIG", "/etc/torwache/torwache.toml").into()
}

fn list_sources() -> Result<Vec<Source>, String> {
    ip_lists::sources(|name| std::env::var(name).ok())
}

/// The lists the service would load: `check` and `show` apply the same rules as the start.
fn loaded_lists() -> Result<Vec<IpList>, String> {
    Ok(list_sources()?.iter().map(|s| s.list).collect())
}

fn show_integration(file: &Path, name: &str) -> Result<(), String> {
    show(file, name, &loaded_lists()?).map(|t| print!("{t}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        [] => start(),
        ["check", file] => loaded_lists()
            .and_then(|lists| check_file(Path::new(file), &lists))
            .map(|names| println!("{file} is valid: {}", names.join(", "))),
        ["show", name] => show_integration(&config_path(), name),
        ["show", name, file] => show_integration(Path::new(file), name),
        _ => Err(HELP.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn warn(service: &Service) {
    for warning in service.warnings() {
        eprintln!("{warning}");
    }
}

async fn listen(address: &str) -> Result<(TcpListener, SocketAddr), String> {
    let error = |e| format!("{address}: {}", system_error(&e));
    let l = TcpListener::bind(address).await.map_err(error)?;
    let actual = l.local_addr().map_err(error)?;
    Ok((l, actual))
}

async fn until_stop(mut stop: watch::Receiver<bool>) {
    let _ = stop.wait_for(|s| *s).await;
}

#[tokio::main]
async fn start() -> Result<(), String> {
    let proxies = env_or("TORWACHE_PROXIES", "");
    let proxies = proxies
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            Network::parse(p).ok_or_else(|| format!("TORWACHE_PROXIES: \"{p}\" is not a network"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let paths = Paths {
        config: config_path(),
        key: env_or("TORWACHE_KEY_FILE", "/run/secrets/torwache_key").into(),
        used: env_or("TORWACHE_USED_FILE", "/var/lib/torwache/used").into(),
        lists: env_or("TORWACHE_LIST_DIR", "/var/lib/torwache/lists").into(),
    };
    if !paths.used.exists() {
        eprintln!("No used file: challenges from before this start are rejected.");
    }
    let sources = list_sources()?;
    let loaded: Vec<IpList> = sources.iter().map(|s| s.list).collect();
    let service = Arc::new(Service::start(paths, &loaded, now_ms())?);
    warn(&service);

    let listen_for = |kind| signal(kind).map_err(|e| format!("signal: {e}"));
    let mut term = listen_for(SignalKind::terminate())?;
    let mut interrupt = listen_for(SignalKind::interrupt())?;
    let mut hangup = listen_for(SignalKind::hangup())?;

    let (api, api_address) = listen(&env_or("TORWACHE_ADDRESS", "0.0.0.0:8080")).await?;
    let (counters, counters_address) =
        listen(&env_or("TORWACHE_COUNTERS_ADDRESS", "127.0.0.1:8081")).await?;

    let (stopper, stop) = watch::channel(false);
    let router = http::api(service.clone(), proxies);
    let api = axum::serve(
        api,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(until_stop(stop.clone()));
    let counters = axum::serve(counters, http::counters(service.clone()))
        .with_graceful_shutdown(until_stop(stop));
    let server = tokio::spawn(async { tokio::join!(api.into_future(), counters.into_future()) });
    eprintln!("torwache listening on {api_address}, counters on {counters_address}");

    ip_lists::keep_fresh(service.clone(), sources);

    let mut tick = tokio::time::interval(Duration::from_secs(10));
    loop {
        tokio::select! {
            _ = term.recv() => break,
            _ = interrupt.recv() => break,
            _ = hangup.recv() => match service.reload() {
                Ok(()) => {
                    eprintln!("settings reloaded");
                    warn(&service);
                }
                Err(e) => eprintln!("reload failed, the previous settings stay in force: {e}"),
            },
            _ = tick.tick() => service.prune(now_ms()),
        }
    }
    // finish running requests, but do not wait forever
    let _ = stopper.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(10), server).await;
    Ok(())
}
