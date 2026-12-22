//! A simulated name server on loopback: tests never ask a real resolver. It answers like a
//! recursive resolver: for a name with a CNAME it returns the whole chain and the addresses at
//! its end.

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct Entry {
    pub cname: Option<String>,
    pub a: Vec<Ipv4Addr>,
    pub aaaa: Vec<Ipv6Addr>,
}

type Zone = Arc<Mutex<BTreeMap<String, Entry>>>;

pub struct FakeDns {
    pub address: SocketAddr,
    zone: Zone,
    muted: Arc<AtomicBool>,
    faults: Faults,
}

/// One question that goes wrong: (name, query type) and whether it is lost or gets SERVFAIL.
type Faults = Arc<Mutex<BTreeMap<(String, u16), Fault>>>;

#[derive(Clone, Copy)]
pub enum Fault {
    Lost,
    ServFail,
}

impl FakeDns {
    pub fn start() -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        let zone = Zone::default();
        let served = zone.clone();
        let muted = Arc::new(AtomicBool::new(false));
        let silent = muted.clone();
        let faults = Faults::default();
        let failing = faults.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 512];
            while let Ok((length, from)) = socket.recv_from(&mut buffer) {
                if silent.load(Ordering::Relaxed) {
                    continue;
                }
                if let Some(answer) = respond(&served, &failing, &buffer[..length]) {
                    let _ = socket.send_to(&answer, from);
                }
            }
        });
        Self {
            address,
            zone,
            muted,
            faults,
        }
    }

    /// A muted server receives questions and does not answer.
    pub fn mute(&self, on: bool) {
        self.muted.store(on, Ordering::Relaxed);
    }

    /// Only the questions of this type (1 A, 28 AAAA) about `name` go wrong; `None` heals.
    pub fn fault(&self, name: &str, kind: u16, fault: Option<Fault>) {
        let mut faults = self.faults.lock().unwrap();
        let key = (name.to_string(), kind);
        match fault {
            Some(fault) => faults.insert(key, fault),
            None => faults.remove(&key),
        };
    }

    pub fn set(&self, name: &str, entry: Entry) {
        self.zone.lock().unwrap().insert(name.to_string(), entry);
    }

    pub fn remove(&self, name: &str) {
        self.zone.lock().unwrap().remove(name);
    }

    pub fn cname(&self, name: &str, to: &str) {
        self.set(
            name,
            Entry {
                cname: Some(to.into()),
                ..Entry::default()
            },
        );
    }

    pub fn addresses(&self, name: &str, a: &[&str], aaaa: &[&str]) {
        self.set(
            name,
            Entry {
                cname: None,
                a: a.iter().map(|x| x.parse().unwrap()).collect(),
                aaaa: aaaa.iter().map(|x| x.parse().unwrap()).collect(),
            },
        );
    }
}

fn write_name(out: &mut Vec<u8>, name: &str) {
    for label in name.split('.') {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
}

fn record(out: &mut Vec<u8>, first: bool, owner: &str, kind: u16, data: &[u8]) {
    if first {
        // compressed: points at the question name
        out.extend_from_slice(&[0xC0, 0x0C]);
    } else {
        write_name(out, owner);
    }
    out.extend_from_slice(&kind.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&60u32.to_be_bytes());
    out.extend_from_slice(&(data.len() as u16).to_be_bytes());
    out.extend_from_slice(data);
}

fn respond(zone: &Zone, faults: &Faults, query: &[u8]) -> Option<Vec<u8>> {
    if query.len() < 12 {
        return None;
    }
    let mut at = 12;
    let mut labels = Vec::new();
    while *query.get(at)? != 0 {
        let length = query[at] as usize;
        labels.push(String::from_utf8(query.get(at + 1..at + 1 + length)?.to_vec()).ok()?);
        at += 1 + length;
    }
    let question_end = at + 1 + 4;
    let kind = u16::from_be_bytes([*query.get(at + 1)?, *query.get(at + 2)?]);
    let asked = labels.join(".");

    match faults.lock().unwrap().get(&(asked.clone(), kind)) {
        Some(Fault::Lost) => return None,
        Some(Fault::ServFail) => {
            let mut out = query[0..2].to_vec();
            out.extend_from_slice(&0x8182u16.to_be_bytes());
            out.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&query[12..question_end]);
            return Some(out);
        }
        None => {}
    }

    let zone = zone.lock().unwrap();
    let mut answers = Vec::new();
    let mut count = 0u16;
    let mut name = asked.clone();
    let mut known = false;
    let mut end_known = true;
    for _ in 0..16 {
        let Some(entry) = zone.get(&name) else {
            end_known = false;
            break;
        };
        known = true;
        if let Some(next) = &entry.cname {
            let mut data = Vec::new();
            write_name(&mut data, next);
            record(&mut answers, count == 0, &name, 5, &data);
            count += 1;
            name = next.clone();
            continue;
        }
        match kind {
            1 => {
                for a in &entry.a {
                    record(&mut answers, count == 0, &name, 1, &a.octets());
                    count += 1;
                }
            }
            28 => {
                for a in &entry.aaaa {
                    record(&mut answers, count == 0, &name, 28, &a.octets());
                    count += 1;
                }
            }
            _ => {}
        }
        break;
    }
    // like a real resolver: a CNAME to a name that does not exist is NXDOMAIN, with the CNAME in the answer
    let rcode: u16 = if known && end_known { 0 } else { 3 };
    let mut out = Vec::new();
    out.extend_from_slice(&query[0..2]);
    out.extend_from_slice(&(0x8180u16 | rcode).to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&query[12..question_end]);
    out.extend_from_slice(&answers);
    Some(out)
}
