//! Used tokens: in memory and in a small file, written before the answer.
//!
//! Layout: header line `torwache-used 1 <not_before_ms>`, then one line `<id> <until_ms>` each.
//! For **one** instance only.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::Reason;

const HEADER: &str = "torwache-used 1 ";

pub struct UsedList {
    path: PathBuf,
    max: usize,
    entries: HashMap<String, u64>,
    /// Challenges from before this are rejected; stored in the file so that it survives restarts.
    not_before_ms: u64,
    /// Entry lines in the file, expired ones included.
    lines: usize,
    rewrite: bool,
}

impl UsedList {
    /// Reads the file and drops what has expired. If it is missing or unreadable, nothing from
    /// before `now_ms` is valid. Whether it is writable shows when a token is redeemed.
    pub fn open(path: &Path, max: usize, now_ms: u64) -> Self {
        let (not_before_ms, mut entries) = std::fs::read_to_string(path)
            .ok()
            .and_then(|content| parse(&content))
            .unwrap_or_else(|| (now_ms, HashMap::new()));
        entries.retain(|_, until| *until > now_ms);
        let mut used = Self {
            path: path.into(),
            max,
            entries,
            not_before_ms,
            lines: 0,
            rewrite: true,
        };
        // If this fails, the next redemption tries again and reports the error.
        let _ = used.write_all();
        used
    }

    pub(crate) fn consume(
        &mut self,
        id: &str,
        challenge_ms: u64,
        until_ms: u64,
        now_ms: u64,
    ) -> Result<(), Reason> {
        if challenge_ms < self.not_before_ms {
            return Err(Reason::BeforeStart);
        }
        if self.entries.contains_key(id) {
            return Err(Reason::Used);
        }
        if self.entries.len() >= self.max {
            self.entries.retain(|_, until| *until > now_ms);
            if self.entries.len() >= self.max {
                return Err(Reason::Unavailable);
            }
            self.rewrite = true;
        }
        self.entries.insert(id.into(), until_ms);
        let appended = !self.rewrite
            && self.lines < self.max.saturating_mul(2)
            && self.append(id, until_ms).is_ok();
        // After a failed append there may be half a line: write everything anew.
        if !appended && self.write_all().is_err() {
            self.entries.remove(id);
            self.rewrite = true;
            return Err(Reason::Unavailable);
        }
        Ok(())
    }

    fn append(&mut self, id: &str, until_ms: u64) -> io::Result<()> {
        // without `create`: a vanished file needs a header line again
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        file.write_all(format!("{id} {until_ms}\n").as_bytes())?;
        file.sync_data()?;
        self.lines += 1;
        Ok(())
    }

    /// Replaces the file in one step.
    fn write_all(&mut self) -> io::Result<()> {
        let mut content = format!("{HEADER}{}\n", self.not_before_ms);
        for (id, until) in &self.entries {
            content.push_str(&format!("{id} {until}\n"));
        }
        let mut partial = self.path.clone().into_os_string();
        partial.push(".partial");
        let mut file = File::create(&partial)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&partial, &self.path)?;
        let folder = self.path.parent().filter(|p| !p.as_os_str().is_empty());
        File::open(folder.unwrap_or(Path::new(".")))?.sync_all()?;
        self.lines = self.entries.len();
        self.rewrite = false;
        Ok(())
    }
}

/// `None` means unreadable. A last line without line ending stems from a crash in the middle of
/// writing; success was never reported for it.
fn parse(content: &str) -> Option<(u64, HashMap<String, u64>)> {
    let complete = &content[..content.rfind('\n')?];
    let mut lines = complete.split('\n');
    let not_before = lines.next()?.strip_prefix(HEADER)?.parse().ok()?;
    let mut entries = HashMap::new();
    for line in lines {
        let (id, until) = line.split_once(' ')?;
        entries.insert(id.into(), until.parse().ok()?);
    }
    Some((not_before, entries))
}
