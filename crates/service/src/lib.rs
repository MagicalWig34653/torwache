//! The service without HTTP: configuration file, secrets, used file and the stored IP lists
//! around the core (`verification::Guard`). The caller supplies the clock.

pub mod http;
pub mod ip_lists;
pub mod show;

use std::collections::BTreeMap;
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use verification::settings::{self, Integration, IpList};
use verification::{Guard, Settings, SigningKey, UsedList};

pub use verification::{Counters, Issued, ListStatus, Rejection, Request};

/// The used list is at most this long; when it is full, nothing old is pushed out.
const USED_MAX: usize = 100_000;

pub struct Paths {
    pub config: PathBuf,
    pub key: PathBuf,
    pub used: PathBuf,
    /// Directory for the fetched IP lists.
    pub lists: PathBuf,
}

/// A checked configuration file including the secrets.
fn read_settings(path: &Path, loaded: &[IpList]) -> Result<Settings, String> {
    Settings::new(integrations(path, loaded)?, |name, i| {
        std::fs::read(&i.secret_file).map_err(|e| {
            format!(
                "[integration.{name}]: secret_file {} is not readable: {}",
                i.secret_file.display(),
                system_error(&e)
            )
        })
    })
}

/// Why a file or address does not work, in plain words.
pub fn system_error(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "it does not exist".into(),
        io::ErrorKind::PermissionDenied => "permission denied".into(),
        io::ErrorKind::IsADirectory => "it is a directory".into(),
        io::ErrorKind::AddrInUse => "the address is already in use".into(),
        io::ErrorKind::AddrNotAvailable => "this machine does not have that address".into(),
        io::ErrorKind::InvalidInput => "not a valid address (example: 127.0.0.1:8080)".into(),
        _ => format!("operating system error ({e})"),
    }
}

/// Only the settings, without secrets (for `show`).
fn integrations(path: &Path, loaded: &[IpList]) -> Result<BTreeMap<String, Integration>, String> {
    let place = path.display();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{place} is not readable: {}", system_error(&e)))?;
    let all = settings::load(&text, loaded).map_err(|e| format!("{place}: {e}"))?;
    if all.is_empty() {
        return Err(format!("{place}: no integration configured"));
    }
    Ok(all)
}

/// Check step for `check`: the same rules as when loading, without changing anything.
pub fn check_file(path: &Path, loaded: &[IpList]) -> Result<Vec<String>, String> {
    read_settings(path, loaded).map(|s| s.integrations().keys().cloned().collect())
}

pub struct Service {
    guard: Guard,
    config_path: PathBuf,
    lists_dir: PathBuf,
}

impl Deref for Service {
    type Target = Guard;

    fn deref(&self) -> &Guard {
        &self.guard
    }
}

impl Service {
    pub fn start(paths: Paths, loaded: &[IpList], now_ms: u64) -> Result<Self, String> {
        let place = paths.key.display();
        let bytes = std::fs::read(&paths.key)
            .map_err(|e| format!("signing key {place} is not readable: {}", system_error(&e)))?;
        let key = SigningKey::new(&bytes)
            .ok_or_else(|| format!("signing key {place} is shorter than 32 bytes"))?;
        let settings = read_settings(&paths.config, loaded)?;
        let used = Mutex::new(UsedList::open(&paths.used, USED_MAX, now_ms));
        let guard = Guard::new(key, settings, loaded, Box::new(used));
        for &list in loaded {
            ip_lists::restore(&guard, &paths.lists, list);
        }
        Ok(Self {
            guard,
            config_path: paths.config,
            lists_dir: paths.lists,
        })
    }

    /// Reads file and secrets again. On an error the last good version stays in force.
    pub fn reload(&self) -> Result<(), String> {
        let new = read_settings(&self.config_path, self.guard.loaded_lists())?;
        self.guard.replace(new);
        Ok(())
    }

    /// Takes over new content of a list after the checks and stores it on the volume.
    pub fn update_list(
        &self,
        list: IpList,
        files: &[String],
        now_ms: u64,
    ) -> Result<usize, String> {
        let entries = self
            .guard
            .update_list(list, files, now_ms)
            .map_err(|e| e.to_string())?;
        // if the volume fails, the list still counts until the next restart
        if let Err(e) = ip_lists::store(&self.lists_dir, list, files, now_ms) {
            eprintln!("IP list {}: not stored: {e}", list.name());
        }
        Ok(entries)
    }
}
