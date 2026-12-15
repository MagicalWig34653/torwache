//! Aufgaben je Einbindung und Besucher-IP in festen Zeitfenstern, nur im Speicher.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};

/// Mehr verschiedene Absender werden nicht mitgezählt: lieber eine Lücke als echte Besucher
/// abzulehnen; die Rechenaufgabe gilt trotzdem.
const HOECHSTENS: usize = 100_000;

struct Fenster {
    seit_ms: u64,
    ende_ms: u64,
    anzahl: u32,
}

#[derive(Default)]
pub struct Raten(HashMap<(String, IpAddr), Fenster>);

/// IPv6 zählt je /64: so viel bekommt ein einzelner Anschluss.
fn absender(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() & !u128::from(u64::MAX)).into(),
        v4 => v4,
    }
}

impl Raten {
    /// Die wievielte Aufgabe im Fenster das ist. Ab `ablehnen_ab` wird abgelehnt und nicht
    /// mitgezählt; der Fehler nennt die Sekunden bis zum nächsten Fenster.
    pub fn zaehle(
        &mut self,
        einbindung: &str,
        ip: IpAddr,
        fenster_s: u32,
        ablehnen_ab: u32,
        jetzt_ms: u64,
    ) -> Result<u32, u64> {
        let schluessel = (einbindung.to_string(), absender(ip));
        if self.0.len() >= HOECHSTENS && !self.0.contains_key(&schluessel) {
            return Ok(1);
        }
        let dauer = u64::from(fenster_s) * 1000;
        let f = self.0.entry(schluessel).or_insert(Fenster {
            seit_ms: jetzt_ms,
            ende_ms: 0,
            anzahl: 0,
        });
        if jetzt_ms >= f.seit_ms + dauer {
            (f.seit_ms, f.anzahl) = (jetzt_ms, 0);
        }
        f.ende_ms = f.seit_ms + dauer;
        if f.anzahl + 1 >= ablehnen_ab {
            return Err((f.ende_ms - jetzt_ms).div_ceil(1000));
        }
        f.anzahl += 1;
        Ok(f.anzahl)
    }

    /// Vergisst abgelaufene Fenster: eine IP bleibt höchstens so lange wie ihr Fenster.
    pub fn raeume(&mut self, jetzt_ms: u64) {
        self.0.retain(|_, f| f.ende_ms > jetzt_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abgelaufene_fenster_werden_vergessen() {
        let mut r = Raten::default();
        let ip = "192.0.2.1".parse().unwrap();
        assert_eq!(r.zaehle("a", ip, 60, 10, 0), Ok(1));
        r.raeume(59_999);
        assert_eq!(r.0.len(), 1);
        r.raeume(60_000);
        assert!(r.0.is_empty());
    }
}
