//! `torwache zeige <einbindung>`: je Wert, was gilt und woher es kommt.

use std::fmt::{Display, Write};
use std::path::Path;

use pruefung::einstellungen::{Herkunft, IpListe, Modus, Signal, Wert};

struct Tabelle(String);

impl Tabelle {
    fn zeile(&mut self, feld: &str, wert: impl Display, herkunft: impl Display) {
        let _ = writeln!(self.0, "{feld:<40} {wert:<23} {herkunft}");
    }

    fn feld<T>(&mut self, feld: &str, wert: impl Display, w: &Wert<T>) {
        self.zeile(feld, wert, format_args!("{:?}", w.herkunft));
    }

    fn signal(&mut self, feld: &str, s: &Signal) {
        let bits = s.zuschlag_bits;
        match s.modus.wert {
            Modus::Aus => self.feld(feld, "aus", &s.modus),
            Modus::Zaehlen => self.feld(feld, "zaehlen", &s.modus),
            Modus::Erschweren => {
                self.feld(feld, format_args!("erschweren (+{})", bits.wert), &s.modus);
                if ![Herkunft::Eingebaut, s.modus.herkunft].contains(&bits.herkunft) {
                    self.feld(&format!("{feld}.zuschlag_bits"), bits.wert, &bits);
                }
            }
        }
    }
}

fn an(wert: bool) -> &'static str {
    if wert { "an" } else { "aus" }
}

fn liste(alle: impl Iterator<Item = String>) -> String {
    let alle: Vec<String> = alle.collect();
    if alle.is_empty() {
        "keine".into()
    } else {
        alle.join(", ")
    }
}

pub fn zeige(pfad: &Path, name: &str, geladen: &[IpListe]) -> Result<String, String> {
    let alle = crate::einbindungen(pfad, geladen)?;
    let e = alle.get(name).ok_or_else(|| {
        let namen: Vec<&str> = alle.keys().map(String::as_str).collect();
        format!(
            "Einbindung „{name}“ gibt es nicht. Vorhanden: {}",
            namen.join(", ")
        )
    })?;

    let mut t = Tabelle(String::new());
    t.zeile(&format!("Einbindung {name}"), "Wert", "Herkunft");
    t.feld("hosts", e.hosts.wert.join(", "), &e.hosts);

    // Eine Sammelzeile nur, wenn alle ihre Werte dieselbe Herkunft haben.
    let (alter_an, ms) = (e.mindestalter_an, e.mindestalter_ms);
    let sekunden = format!(
        "{} s",
        (ms.wert as f64 / 1000.0).to_string().replace('.', ",")
    );
    if alter_an.herkunft == ms.herkunft {
        let wert = format!("{}, {sekunden}", an(alter_an.wert));
        t.feld("mindestalter", wert, &alter_an);
    } else {
        t.feld("mindestalter.modus", an(alter_an.wert), &alter_an);
        t.feld("mindestalter.sekunden", sekunden, &ms);
    }

    t.feld("pow", format_args!("{} Bit", e.pow_bits.wert), &e.pow_bits);

    let (rate_an, fenster, ab, nein) = (e.rate_an, e.fenster_s, e.erschweren_ab, e.ablehnen_ab);
    if [fenster.herkunft, ab.herkunft, nein.herkunft] == [rate_an.herkunft; 3] {
        let wert = format!(
            "{}, {} / {} je {} s",
            an(rate_an.wert),
            ab.wert,
            nein.wert,
            fenster.wert
        );
        t.feld("rate", wert, &rate_an);
    } else {
        t.feld("rate.modus", an(rate_an.wert), &rate_an);
        t.feld("rate.fenster_s", fenster.wert, &fenster);
        t.feld("rate.erschweren_ab", ab.wert, &ab);
        t.feld("rate.ablehnen_ab", nein.wert, &nein);
    }

    t.signal("automation", &e.automation);
    t.signal("ip_listen.tor", &e.tor);
    t.signal("ip_listen.spamhaus_drop", &e.spamhaus_drop);
    t.signal("ip_listen.rechenzentren", &e.rechenzentren);

    let netze = e.ausnahme_ips.wert.iter();
    t.feld(
        "ausnahme_ips",
        liste(netze.map(|n| format!("{}/{}", n.adresse, n.praefix))),
        &e.ausnahme_ips,
    );
    Ok(t.0)
}
