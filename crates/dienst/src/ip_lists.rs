//! The IP lists of the service: sources from the environment, fetching, the copy on the volume.
//! Lists live only there, never in the repository or the image. A visitor address never leaves
//! the service.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use std::{fs, io, thread};

use pruefung::einstellungen::IpListe;
use pruefung::ip_list::{IpSet, ListError};

use crate::Dienst;
use crate::http::jetzt_ms;

const HOUR_MS: u64 = 3_600_000;
/// An older list no longer counts.
const STALE_AFTER_MS: u64 = 7 * 24 * HOUR_MS;
const FETCH_TIMEOUT: Duration = Duration::from_secs(60);
const LARGEST_FILE: u64 = 10 * 1024 * 1024;
const HEADER: &str = "torwache-list 1 ";

/// What is fixed per list; the addresses can be changed by the operator.
struct Kind {
    list: IpListe,
    name: &'static str,
    env: &'static str,
    urls: &'static str,
    refresh_ms: u64,
    min_entries: usize,
}

const KINDS: [Kind; 3] = [
    Kind {
        list: IpListe::Tor,
        name: "tor",
        env: "TORWACHE_LIST_TOR",
        urls: "https://check.torproject.org/torbulkexitlist",
        refresh_ms: HOUR_MS,
        min_entries: 200,
    },
    Kind {
        list: IpListe::SpamhausDrop,
        name: "spamhaus_drop",
        env: "TORWACHE_LIST_SPAMHAUS_DROP",
        urls: "https://www.spamhaus.org/drop/drop.txt,https://www.spamhaus.org/drop/dropv6.txt",
        refresh_ms: 24 * HOUR_MS,
        min_entries: 500,
    },
    Kind {
        list: IpListe::Rechenzentren,
        name: "rechenzentren",
        env: "TORWACHE_LIST_RECHENZENTREN",
        urls: "https://raw.githubusercontent.com/X4BNet/lists_vpn/main/output/datacenter/ipv4.txt,\
               https://raw.githubusercontent.com/X4BNet/lists_vpn/main/output/datacenter/ipv6.txt",
        refresh_ms: 24 * HOUR_MS,
        min_entries: 5_000,
    },
];

fn kind(list: IpListe) -> &'static Kind {
    KINDS
        .iter()
        .find(|k| k.list == list)
        .expect("every list has a kind")
}

/// The name in counters, `healthz`, logs and on the volume.
pub fn name(list: IpListe) -> &'static str {
    kind(list).name
}

/// Where a loaded list comes from.
#[derive(Debug, Clone)]
pub struct Source {
    pub list: IpListe,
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
                "{}: nur https-Adressen (mit Komma getrennt) oder „off“",
                k.env
            ));
        }
        all.push(Source { list: k.list, urls });
    }
    Ok(all)
}

/// A list in use and when it was fetched.
pub(crate) struct Loaded {
    pub set: IpSet,
    pub fetched_ms: u64,
}

impl Loaded {
    pub fn is_fresh(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.fetched_ms) <= STALE_AFTER_MS
    }

    pub fn age_hours(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.fetched_ms) / HOUR_MS
    }
}

fn check(list: IpListe, files: &[&str], previous: Option<usize>) -> Result<IpSet, ListError> {
    IpSet::check(files, kind(list).min_entries, previous)
}

/// Checks new content against the list in use. A stale list no longer limits the size.
pub(crate) fn accept(
    list: IpListe,
    files: &[String],
    current: Option<&Loaded>,
    now_ms: u64,
) -> Result<Loaded, ListError> {
    let previous = current.filter(|c| c.is_fresh(now_ms)).map(|c| c.set.len());
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    Ok(Loaded {
        set: check(list, &files, previous)?,
        fetched_ms: now_ms,
    })
}

/// Writes the files as downloaded, so that copyright and date lines stay with the data.
pub(crate) fn store(dir: &Path, list: IpListe, files: &[String], now_ms: u64) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut content = format!("{HEADER}{now_ms}\n");
    for file in files {
        content.push_str(file);
        if !file.ends_with('\n') {
            content.push('\n');
        }
    }
    let target = dir.join(format!("{}.list", name(list)));
    let partial = target.with_extension("partial");
    fs::write(&partial, content)?;
    fs::rename(partial, target)
}

/// The stored copy, if there is one that still passes the checks.
pub(crate) fn restore(dir: &Path, list: IpListe) -> Option<Loaded> {
    let content = fs::read_to_string(dir.join(format!("{}.list", name(list)))).ok()?;
    let (first, rest) = content.split_once('\n')?;
    let fetched_ms = first.strip_prefix(HEADER)?.parse().ok()?;
    let set = check(list, &[rest], None).ok()?;
    Some(Loaded { set, fetched_ms })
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

fn update(dienst: &Dienst, source: &Source) -> Result<usize, String> {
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
    dienst.update_list(source.list, &files, jetzt_ms())
}

/// Fetches every list when it is due, in its own thread; after a failure again in an hour.
pub fn keep_fresh(dienst: Arc<Dienst>, sources: Vec<Source>) {
    if sources.is_empty() {
        return;
    }
    thread::spawn(move || {
        let mut due: Vec<(Source, u64)> = sources
            .into_iter()
            .map(|s| {
                let stored = dienst.fetched_ms(s.list);
                let next = stored.map_or(0, |ms| ms + kind(s.list).refresh_ms);
                (s, next)
            })
            .collect();
        loop {
            for (source, next) in &mut due {
                if jetzt_ms() < *next {
                    continue;
                }
                let list = name(source.list);
                let wait = match update(&dienst, source) {
                    Ok(entries) => {
                        eprintln!("IP list {list}: {entries} entries");
                        kind(source.list).refresh_ms
                    }
                    Err(e) => {
                        let state = if dienst.fetched_ms(source.list).is_some() {
                            "not updated, the last good one stays"
                        } else {
                            "not loaded yet"
                        };
                        eprintln!("IP list {list}: {state}: {e}");
                        HOUR_MS
                    }
                };
                *next = jetzt_ms() + wait;
            }
            thread::sleep(Duration::from_secs(60));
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
