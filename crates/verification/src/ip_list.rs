//! IP lists (KONZEPT.md section 5): parsing, checks and lookup. No network, no files.
//!
//! One address or network per line; `;` and `#` start a comment. A list is taken over only as a
//! whole: a single bad line rejects it, and the caller keeps the last good one.

use crate::settings::IpList;

use std::net::IpAddr;

use crate::settings::Network;

/// Widest network a list may contain.
const WIDEST_V4: u8 = 8;
const WIDEST_V6: u8 = 19;

/// Private and reserved IPv4 ranges.
const RESERVED_V4: &[(&str, u8)] = &[
    ("0.0.0.0", 8),
    ("10.0.0.0", 8),
    ("100.64.0.0", 10),
    ("127.0.0.0", 8),
    ("169.254.0.0", 16),
    ("172.16.0.0", 12),
    ("192.0.0.0", 24),
    ("192.0.2.0", 24),
    ("192.168.0.0", 16),
    ("198.18.0.0", 15),
    ("198.51.100.0", 24),
    ("203.0.113.0", 24),
    ("224.0.0.0", 3),
];
/// IPv6: only global unicast is public, minus protocol assignments and documentation ranges.
const GLOBAL_V6: (&str, u8) = ("2000::", 3);
const RESERVED_V6: &[(&str, u8)] = &[("2001::", 23), ("2001:db8::", 32), ("3fff::", 20)];

/// Why a list was not taken over. Lines are counted over all files of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    Unreadable { line: usize },
    Reserved { line: usize },
    TooWide { line: usize },
    Empty,
    TooFew { found: usize, min: usize },
    SizeJump { previous: usize, found: usize },
}

impl std::fmt::Display for ListError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable { line } => {
                write!(f, "line {line} is not an address or network")
            }
            Self::Reserved { line } => write!(f, "line {line} is a private or reserved range"),
            Self::TooWide { line } => write!(
                f,
                "line {line} is wider than /{WIDEST_V4} (IPv6 /{WIDEST_V6})"
            ),
            Self::Empty => f.write_str("a file has no entries"),
            Self::TooFew { found, min } => write!(f, "{found} entries, at least {min} expected"),
            Self::SizeJump { previous, found } => write!(
                f,
                "size changed by more than half ({previous} to {found} entries)"
            ),
        }
    }
}

impl std::error::Error for ListError {}

/// Sorted, merged address ranges.
#[derive(Debug, Default)]
pub struct IpSet {
    v4: Vec<(u128, u128)>,
    v6: Vec<(u128, u128)>,
    entries: usize,
}

/// First and last address of a network.
fn range(net: Network) -> (u128, u128) {
    let (address, width) = match net.address {
        IpAddr::V4(a) => (u128::from(a.to_bits()), 32),
        IpAddr::V6(a) => (a.to_bits(), 128),
    };
    let host = u128::MAX
        .checked_shr(128 - width + u32::from(net.prefix))
        .unwrap_or(0);
    (address & !host, address | host)
}

fn fixed(net: (&str, u8)) -> (u128, u128) {
    range(Network {
        address: net.0.parse().expect("constant address"),
        prefix: net.1,
    })
}

fn is_public(net: Network) -> bool {
    let (first, last) = range(net);
    let overlaps = |reserved: &&(&str, u8)| {
        let (from, to) = fixed(**reserved);
        first <= to && from <= last
    };
    if net.address.is_ipv4() {
        !RESERVED_V4.iter().any(|r| overlaps(&r))
    } else {
        let (from, to) = fixed(GLOBAL_V6);
        from <= first && last <= to && !RESERVED_V6.iter().any(|r| overlaps(&r))
    }
}

fn merge(mut ranges: Vec<(u128, u128)>) -> Vec<(u128, u128)> {
    ranges.sort_unstable();
    ranges.dedup_by(|next, kept| {
        let overlaps = next.0 <= kept.1;
        if overlaps {
            kept.1 = kept.1.max(next.1);
        }
        overlaps
    });
    ranges
}

impl IpSet {
    /// Parses and checks all files of one list. `previous` is the entry count of the list in use.
    pub fn check(
        files: &[&str],
        min_entries: usize,
        previous: Option<usize>,
    ) -> Result<Self, ListError> {
        let (mut v4, mut v6) = (Vec::new(), Vec::new());
        let mut line = 0;
        for file in files {
            let before = v4.len() + v6.len();
            for text in file.lines() {
                line += 1;
                let text = text.split([';', '#']).next().unwrap_or_default().trim();
                if text.is_empty() {
                    continue;
                }
                let net = Network::parse(text).ok_or(ListError::Unreadable { line })?;
                let widest = if net.address.is_ipv4() {
                    WIDEST_V4
                } else {
                    WIDEST_V6
                };
                // reserved first: `224.0.0.0/3` is both, and "reserved" says more
                if !is_public(net) {
                    return Err(ListError::Reserved { line });
                }
                if net.prefix < widest {
                    return Err(ListError::TooWide { line });
                }
                if net.address.is_ipv4() {
                    v4.push(range(net));
                } else {
                    v6.push(range(net));
                }
            }
            if v4.len() + v6.len() == before {
                return Err(ListError::Empty);
            }
        }
        let found = v4.len() + v6.len();
        if found < min_entries {
            return Err(ListError::TooFew {
                found,
                min: min_entries,
            });
        }
        if let Some(previous) = previous
            && found.abs_diff(previous) * 2 > previous
        {
            return Err(ListError::SizeJump { previous, found });
        }
        Ok(Self {
            v4: merge(v4),
            v6: merge(v6),
            entries: found,
        })
    }

    /// Entries as written in the files.
    pub fn len(&self) -> usize {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }

    /// An IPv4 address written as IPv6 counts as IPv4.
    pub fn contains(&self, ip: IpAddr) -> bool {
        let (ranges, address) = match ip.to_canonical() {
            IpAddr::V4(a) => (&self.v4, u128::from(a.to_bits())),
            IpAddr::V6(a) => (&self.v6, a.to_bits()),
        };
        let after = ranges.partition_point(|r| r.0 <= address);
        after > 0 && address <= ranges[after - 1].1
    }
}

/// An older list no longer counts.
const STALE_AFTER_MS: u64 = 7 * 24 * HOUR_MS;
const HOUR_MS: u64 = 3_600_000;

impl IpList {
    /// The name in settings, counters, `healthz`, logs and on the volume.
    pub fn name(self) -> &'static str {
        match self {
            IpList::Tor => "tor",
            IpList::SpamhausDrop => "spamhaus_drop",
            IpList::Datacenter => "datacenter",
        }
    }

    /// With fewer entries a download is not taken over.
    fn min_entries(self) -> usize {
        match self {
            IpList::Tor => 200,
            IpList::SpamhausDrop => 500,
            IpList::Datacenter => 5_000,
        }
    }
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

    /// Checks new content against the list in use. A stale list no longer limits the size.
    pub fn accept(
        list: IpList,
        files: &[&str],
        current: Option<&Loaded>,
        now_ms: u64,
    ) -> Result<Self, ListError> {
        let previous = current.filter(|c| c.is_fresh(now_ms)).map(|c| c.set.len());
        Ok(Self {
            set: IpSet::check(files, list.min_entries(), previous)?,
            fetched_ms: now_ms,
        })
    }
}
