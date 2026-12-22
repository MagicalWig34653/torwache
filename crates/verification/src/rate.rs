//! Challenges per integration and visitor IP, or IP list, in fixed time windows, in memory only.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};

use crate::settings::IpList;

/// More distinct senders than this are not counted: better a gap than slowing real visitors;
/// the proof of work still applies.
const MAX_SENDERS: usize = 100_000;

struct Window {
    since_ms: u64,
    end_ms: u64,
    number: u32,
}

/// What a window counts.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    Sender(IpAddr),
    /// All addresses of one list together.
    List(IpList),
}

#[derive(Default)]
pub(crate) struct Rates(HashMap<(String, Source), Window>);

/// IPv6 counts per /64: that is what a single connection gets.
fn sender(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() & !u128::from(u64::MAX)).into(),
        v4 => v4,
    }
}

impl Rates {
    /// Which challenge in the window this is. Nothing is refused here: visitors and a bulk
    /// sender can share one address, so the caller only makes the work harder.
    pub fn count(&mut self, integration: &str, source: Source, window_s: u32, now_ms: u64) -> u32 {
        let source = match source {
            Source::Sender(ip) => Source::Sender(sender(ip)),
            list => list,
        };
        let key = (integration.to_string(), source);
        // a list is one window per integration, so it needs no limit
        let limited = matches!(source, Source::Sender(_));
        if limited && self.0.len() >= MAX_SENDERS && !self.0.contains_key(&key) {
            return 1;
        }
        let duration = u64::from(window_s) * 1000;
        let w = self.0.entry(key).or_insert(Window {
            since_ms: now_ms,
            end_ms: 0,
            number: 0,
        });
        if now_ms >= w.since_ms + duration {
            (w.since_ms, w.number) = (now_ms, 0);
        }
        w.end_ms = w.since_ms + duration;
        w.number = w.number.saturating_add(1);
        w.number
    }

    /// Forgets expired windows: an IP stays at most as long as its window.
    pub fn prune(&mut self, now_ms: u64) {
        self.0.retain(|_, w| w.end_ms > now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_windows_are_forgotten() {
        let mut r = Rates::default();
        let ip = Source::Sender("192.0.2.1".parse().unwrap());
        assert_eq!(r.count("a", ip, 60, 0), 1);
        r.prune(59_999);
        assert_eq!(r.0.len(), 1);
        r.prune(60_000);
        assert!(r.0.is_empty());
    }
}
