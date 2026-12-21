//! Challenges per integration and visitor IP in fixed time windows, in memory only.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};

/// More distinct senders than this are not counted: better a gap than rejecting real visitors;
/// the proof of work still applies.
const MAX_SENDERS: usize = 100_000;

struct Window {
    since_ms: u64,
    end_ms: u64,
    number: u32,
}

/// One customer can hold a whole /48, that is 65 536 senders. All of them together get wider
/// limits than one, so that real neighbours behind the same prefix are not held up.
const PREFIX_RAISE_FACTOR: u32 = 8;
const PREFIX_REJECT_FACTOR: u32 = 16;

/// Integration, network address and prefix length.
type Key = (String, IpAddr, u8);

#[derive(Default)]
pub(crate) struct Rates(HashMap<Key, Window>);

/// What one address is counted as: IPv4 as itself, IPv6 per /64 (that is what a single
/// connection gets) and in addition per /48.
fn senders(ip: IpAddr) -> (IpAddr, u8, Option<IpAddr>) {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let masked = |prefix: u32| {
                IpAddr::from(Ipv6Addr::from_bits(
                    v6.to_bits() & (u128::MAX << (128 - prefix)),
                ))
            };
            (masked(64), 64, Some(masked(48)))
        }
        v4 => (v4, 32, None),
    }
}

impl Rates {
    /// Counts one challenge and says whether the next one has to be harder. From `reject_at` on
    /// it is rejected and not counted; the error gives the seconds until the next window.
    pub fn count(
        &mut self,
        integration: &str,
        ip: IpAddr,
        window_s: u32,
        raise_at: u32,
        reject_at: u32,
        now_ms: u64,
    ) -> Result<bool, u64> {
        let (address, length, wider) = senders(ip);
        let duration = u64::from(window_s) * 1000;
        let limits = [
            wider.map(|network| {
                (
                    (integration.to_string(), network, 48),
                    raise_at.saturating_mul(PREFIX_RAISE_FACTOR),
                    reject_at.saturating_mul(PREFIX_REJECT_FACTOR),
                )
            }),
            Some((
                (integration.to_string(), address, length),
                raise_at,
                reject_at,
            )),
        ];
        // first ask every limit, so that a rejected challenge neither counts nor takes up room
        for (key, _, reject_at) in limits.iter().flatten() {
            let running = self.0.get(key).filter(|w| now_ms < w.since_ms + duration);
            if running.map_or(0, |w| w.number) + 1 >= *reject_at {
                let end_ms = running.map_or(now_ms, |w| w.since_ms) + duration;
                return Err((end_ms - now_ms).div_ceil(1000));
            }
        }
        let mut raised = false;
        for (key, raise_at, _) in limits.into_iter().flatten() {
            if self.0.len() >= MAX_SENDERS && !self.0.contains_key(&key) {
                continue;
            }
            let w = self.0.entry(key).or_insert(Window {
                since_ms: now_ms,
                end_ms: 0,
                number: 0,
            });
            if now_ms >= w.since_ms + duration {
                (w.since_ms, w.number) = (now_ms, 0);
            }
            w.end_ms = w.since_ms + duration;
            w.number += 1;
            raised |= w.number >= raise_at;
        }
        Ok(raised)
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
        let ip = "192.0.2.1".parse().unwrap();
        assert_eq!(r.count("a", ip, 60, 5, 10, 0), Ok(false));
        r.prune(59_999);
        assert_eq!(r.0.len(), 1);
        r.prune(60_000);
        assert!(r.0.is_empty());
    }

    #[test]
    fn a_rejected_prefix_takes_no_more_room() {
        let mut r = Rates::default();
        for n in 0..100 {
            let ip = format!("2001:db8:1:{n:x}::1").parse().unwrap();
            let _ = r.count("a", ip, 60, 1, 1 + 1, 0);
        }
        // the /48 itself and the 31 connections it admitted
        assert_eq!(r.0.len(), 32);
    }
}
