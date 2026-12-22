//! The IP lists of the service: sources from the environment, fetching, the copy on the volume.
//! Lists live only there, never in the repository or the image. A visitor address never leaves
//! the service.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use std::{fs, io, thread};

use verification::Guard;
use verification::settings::IpList;

use crate::Service;
use crate::http::now_ms;

const HOUR_MS: u64 = 3_600_000;
const FETCH_TIMEOUT: Duration = Duration::from_secs(60);
const LARGEST_FILE: u64 = 10 * 1024 * 1024;
const HEADER: &str = "torwache-list 1 ";

/// What is fixed per list; the addresses can be changed by the operator.
struct Kind {
    list: IpList,
    env: &'static str,
    urls: &'static str,
    refresh_ms: u64,
}

const KINDS: [Kind; 3] = [
    Kind {
        list: IpList::Tor,
        env: "TORWACHE_LIST_TOR",
        urls: "https://check.torproject.org/torbulkexitlist",
        refresh_ms: HOUR_MS,
    },
    Kind {
        list: IpList::SpamhausDrop,
        env: "TORWACHE_LIST_SPAMHAUS_DROP",
        urls: "https://www.spamhaus.org/drop/drop.txt,https://www.spamhaus.org/drop/dropv6.txt",
        refresh_ms: 24 * HOUR_MS,
    },
    Kind {
        list: IpList::Datacenter,
        env: "TORWACHE_LIST_DATACENTER",
        urls: "https://raw.githubusercontent.com/X4BNet/lists_vpn/main/output/datacenter/ipv4.txt,\
               https://raw.githubusercontent.com/X4BNet/lists_vpn/main/output/datacenter/ipv6.txt",
        refresh_ms: 24 * HOUR_MS,
    },
];

fn kind(list: IpList) -> &'static Kind {
    KINDS
        .iter()
        .find(|k| k.list == list)
        .expect("every list has a kind")
}

/// Where a loaded list comes from.
#[derive(Debug, Clone)]
pub struct Source {
    pub list: IpList,
    urls: Vec<String>,
}

/// `https` only; plain `http` is accepted for this machine (a local mirror).
fn allowed(url: &str) -> bool {
    let local = url.strip_prefix("http://").is_some_and(|rest| {
        let authority = rest.split('/').next().unwrap_or_default();
        let host = authority.rsplit_once(':').map_or(authority, |(h, _)| h);
        !authority.contains('@') && ["127.0.0.1", "localhost", "[::1]"].contains(&host)
    });
    local || url.starts_with("https://")
}

/// The lists this service loads. Per list: unset means the built-in addresses, `off` means not
/// loaded, otherwise addresses separated by commas.
pub fn sources(env: impl Fn(&str) -> Option<String>) -> Result<Vec<Source>, String> {
    let mut all = Vec::new();
    for k in &KINDS {
        let value = env(k.env).unwrap_or_else(|| k.urls.into());
        if value.trim() == "off" {
            continue;
        }
        let urls: Vec<String> = value.split(',').map(|u| u.trim().to_string()).collect();
        if !urls.iter().all(|u| allowed(u)) {
            return Err(format!(
                "{}: only https addresses (separated by commas) or \"off\"",
                k.env
            ));
        }
        all.push(Source { list: k.list, urls });
    }
    Ok(all)
}

/// Writes the files as downloaded, so that copyright and date lines stay with the data.
pub(crate) fn store(dir: &Path, list: IpList, files: &[String], now_ms: u64) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut content = format!("{HEADER}{now_ms}\n");
    for file in files {
        content.push_str(file);
        if !file.ends_with('\n') {
            content.push('\n');
        }
    }
    let target = dir.join(format!("{}.list", list.name()));
    let partial = target.with_extension("partial");
    fs::write(&partial, content)?;
    fs::rename(partial, target)
}

/// Hands the stored copy to the core, if there is one that still passes the checks.
pub(crate) fn restore(guard: &Guard, dir: &Path, list: IpList) {
    let Ok(content) = fs::read_to_string(dir.join(format!("{}.list", list.name()))) else {
        return;
    };
    let Some((first, rest)) = content.split_once('\n') else {
        return;
    };
    let Some(fetched_ms) = first.strip_prefix(HEADER).and_then(|ms| ms.parse().ok()) else {
        return;
    };
    // a copy that no longer passes is like none: the next download replaces it
    let _ = guard.update_list(list, &[rest.to_string()], fetched_ms);
}

fn download(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let fail = |e: ureq::Error| format!("{url}: {e}");
    let mut response = agent.get(url).call().map_err(fail)?;
    if response.status() != 200 {
        return Err(format!("{url}: HTTP {}", response.status()));
    }
    let body = response.body_mut().with_config().limit(LARGEST_FILE);
    body.read_to_string().map_err(fail)
}

fn update(service: &Service, source: &Source) -> Result<usize, String> {
    // a redirect could leave https, so none is followed
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(FETCH_TIMEOUT))
        .max_redirects(0)
        .user_agent("torwache")
        .build()
        .into();
    let files = source
        .urls
        .iter()
        .map(|url| download(&agent, url))
        .collect::<Result<Vec<_>, _>>()?;
    service.update_list(source.list, &files, now_ms())
}

/// Fetches every list when it is due, in its own thread; after a failure again in an hour.
pub fn keep_fresh(service: Arc<Service>, sources: Vec<Source>) {
    if sources.is_empty() {
        return;
    }
    thread::spawn(move || {
        let mut due: Vec<(Source, u64)> = sources
            .into_iter()
            .map(|s| {
                let stored = service.fetched_ms(s.list);
                let next = stored.map_or(0, |ms| ms + kind(s.list).refresh_ms);
                (s, next)
            })
            .collect();
        loop {
            if service.take_refresh_request() {
                for (_, next) in &mut due {
                    *next = 0;
                }
            }
            for (source, next) in &mut due {
                if now_ms() < *next {
                    continue;
                }
                let list = source.list.name();
                let wait = match update(&service, source) {
                    Ok(entries) => {
                        eprintln!("IP list {list}: {entries} entries");
                        kind(source.list).refresh_ms
                    }
                    Err(e) => {
                        let state = if service.fetched_ms(source.list).is_some() {
                            "not updated, the last good one stays"
                        } else {
                            "not loaded yet"
                        };
                        eprintln!("IP list {list}: {state}: {e}");
                        HOUR_MS
                    }
                };
                *next = now_ms() + wait;
            }
            // short, so that "update now" is heard within a second
            thread::sleep(Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_sources_load_all_three_lists() {
        let all = sources(|_| None).unwrap();
        assert_eq!(all.len(), 3);
        assert!(
            all.iter()
                .flat_map(|s| &s.urls)
                .all(|u| u.starts_with("https://"))
        );
    }

    #[test]
    fn plain_http_only_for_this_machine() {
        for ok in [
            "https://example.org/a",
            "http://127.0.0.1:80/a",
            "http://localhost/a",
        ] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in [
            "http://example.org/a",
            "http://127.0.0.1.example.org/a",
            "http://127.0.0.1@example.org/a",
            "ftp://example.org/a",
            "",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
    }
}
