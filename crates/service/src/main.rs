//! `torwache` starts the service.

use std::future::IntoFuture;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use service::dns::UdpResolver;
use service::domains::Target;
use service::http::{self, now_ms};
use service::ip_lists::{self, Source};
use service::{Paths, Service, admin, system_error};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;
use verification::settings::{IpList, Network};

const HELP: &str = "\
torwache                 start the service
torwache recovery-link   print a setup link for one more passkey (the way back when the only
                         one is lost); run it on the machine of the service, with the same
                         environment (TORWACHE_DB_FILE, TORWACHE_ADMIN_ORIGIN)

Integrations and statistics are managed over the API and MCP on the management address, see
README.md. SIGTERM stops the service.
Environment: TORWACHE_ADDRESS, TORWACHE_ADMIN_ADDRESS, TORWACHE_ADMIN_TOKEN_FILE,
TORWACHE_ADMIN_ORIGIN, TORWACHE_PUBLIC_URL, TORWACHE_CONFIG (taken over once into a new database), TORWACHE_DB_FILE, TORWACHE_KEY_FILE,
TORWACHE_PROXIES, TORWACHE_LIST_DIR, TORWACHE_LIST_TOR, TORWACHE_LIST_SPAMHAUS_DROP,
TORWACHE_LIST_DATACENTER, TORWACHE_PUBLIC_HOST, TORWACHE_PUBLIC_IPS, TORWACHE_DNS_SERVER";

fn env_or(name: &str, fallback: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| fallback.into())
}

fn list_sources() -> Result<Vec<Source>, String> {
    ip_lists::sources(|name| std::env::var(name).ok())
}

/// The name server and the public addresses of this server for the domain check; `None` if the
/// system has no name server.
fn domain_check() -> Result<Option<(UdpResolver, Target)>, String> {
    let host = env_or("TORWACHE_PUBLIC_HOST", "");
    let host = host.trim();
    if !host.is_empty() && !verification::settings::is_host_name(host) {
        return Err(format!(
            "TORWACHE_PUBLIC_HOST: \"{host}\" is not a host name (example: torwache.example.org)"
        ));
    }
    let ips = env_or("TORWACHE_PUBLIC_IPS", "")
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            p.parse::<IpAddr>()
                .map_err(|_| format!("TORWACHE_PUBLIC_IPS: \"{p}\" is not an address"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let resolver = match std::env::var("TORWACHE_DNS_SERVER") {
        Ok(server) if !server.trim().is_empty() => UdpResolver::parse(&server)?,
        _ => match UdpResolver::from_system() {
            Ok(resolver) => resolver,
            Err(e) => {
                eprintln!("warning: the domain check is off: {e}. Set TORWACHE_DNS_SERVER.");
                return Ok(None);
            }
        },
    };
    let host = (!host.is_empty()).then(|| host.to_string());
    if host.is_none() && ips.is_empty() {
        eprintln!(
            "note: TORWACHE_PUBLIC_HOST and TORWACHE_PUBLIC_IPS are not set: external domains \
             cannot pass the check yet."
        );
    }
    Ok(Some((resolver, Target::new(host, ips))))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [] => start(),
        [command] if command == "recovery-link" => recovery_link(),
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

fn recovery_link() -> Result<(), String> {
    let db = env_or("TORWACHE_DB_FILE", "/var/lib/torwache/torwache.db");
    let link = service::auth::recovery_link(
        std::path::Path::new(&db),
        env_or("TORWACHE_ADMIN_ORIGIN", "").trim(),
        now_ms(),
    )?;
    println!("{link}");
    eprintln!(
        "Valid for 15 minutes, works once. Open it, set up the new passkey, then remove the lost one."
    );
    Ok(())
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
        config: env_or("TORWACHE_CONFIG", "/etc/torwache/torwache.toml").into(),
        key: env_or("TORWACHE_KEY_FILE", "/run/secrets/torwache_key").into(),
        db: env_or("TORWACHE_DB_FILE", "/var/lib/torwache/torwache.db").into(),
        lists: env_or("TORWACHE_LIST_DIR", "/var/lib/torwache/lists").into(),
    };
    let token_file = PathBuf::from(env_or(
        "TORWACHE_ADMIN_TOKEN_FILE",
        "/run/secrets/admin_token",
    ));
    let token = admin::read_token(&token_file)?;
    let sources = list_sources()?;
    let loaded: Vec<IpList> = sources.iter().map(|s| s.list).collect();
    let mut service = Service::start(paths, &loaded, now_ms())?;
    match env_or("TORWACHE_ADMIN_ORIGIN", "").trim() {
        "" => {}
        origin => service = service.with_admin_origin(origin)?,
    }
    match env_or("TORWACHE_PUBLIC_URL", "").trim() {
        "" => {}
        url => service = service.with_public_url(url),
    }
    if let Some((resolver, target)) = domain_check()? {
        service = service.with_dns(Box::new(resolver), target);
    }
    let service = Arc::new(service);
    warn(&service);
    if let Some(link) = service
        .first_setup_link(now_ms())
        .map_err(|f| f.message().to_string())?
    {
        // the operator's first way in; the people it sets up make the next links themselves
        eprintln!(
            "Nobody can sign in yet. First setup link (valid for 15 minutes, works once): {}",
            link["url"].as_str().unwrap_or_default()
        );
    }

    let listen_for = |kind| signal(kind).map_err(|e| format!("signal: {e}"));
    let mut term = listen_for(SignalKind::terminate())?;
    let mut interrupt = listen_for(SignalKind::interrupt())?;

    let (api, api_address) = listen(&env_or("TORWACHE_ADDRESS", "0.0.0.0:8080")).await?;
    let management = if token.is_some() || service.admin_origin().is_some() {
        let address = env_or("TORWACHE_ADMIN_ADDRESS", "127.0.0.1:8081");
        Some(listen(&address).await?)
    } else {
        eprintln!(
            "No admin token at {} and no TORWACHE_ADMIN_ORIGIN: the management API and MCP are off.",
            token_file.display()
        );
        None
    };

    let (stopper, stop) = watch::channel(false);
    let router = http::api(service.clone(), proxies);
    let api = axum::serve(
        api,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(until_stop(stop.clone()));
    let mut ready = format!("torwache listening on {api_address}");
    let mut servers = tokio::task::JoinSet::new();
    servers.spawn(api.into_future());
    if let Some((listener, address)) = management {
        ready.push_str(&format!(", management on {address}"));
        let server = axum::serve(listener, admin::router(service.clone(), token))
            .with_graceful_shutdown(until_stop(stop));
        servers.spawn(server.into_future());
    }
    eprintln!("{ready}");

    ip_lists::keep_fresh(service.clone(), sources);

    let mut tick = tokio::time::interval(Duration::from_secs(10));
    loop {
        tokio::select! {
            _ = term.recv() => break,
            _ = interrupt.recv() => break,
            _ = tick.tick() => maintain(&service).await,
        }
    }
    // finish running requests, but do not wait forever
    let _ = stopper.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(10), servers.join_all()).await;
    // what was counted since the last tick
    maintain(&service).await;
    Ok(())
}

async fn maintain(service: &Arc<Service>) {
    let service = service.clone();
    let _ = tokio::task::spawn_blocking(move || service.maintain(now_ms())).await;
}
