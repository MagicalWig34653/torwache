//! A small DNS client for the domain check: one question (A or AAAA) to one name server, over UDP
//! with TCP as fallback. A recursive server returns the whole CNAME chain with the answer, so a
//! single question shows where a name leads. Tests replace it by the [`Resolver`] trait.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(3);
const MAX_POINTERS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecordKind {
    A,
    Aaaa,
}

impl RecordKind {
    fn code(self) -> u16 {
        match self {
            RecordKind::A => 1,
            RecordKind::Aaaa => 28,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    Cname { from: String, to: String },
    A(Ipv4Addr),
    Aaaa(Ipv6Addr),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DnsError {
    /// The name does not exist (NXDOMAIN).
    NoSuchDomain,
    /// The name server did not answer or answered with an error.
    Failed(String),
}

/// Where a name leads. A name without records of the asked kind is an empty answer, not an error.
pub trait Resolver: Send + Sync {
    fn lookup(&self, name: &str, kind: RecordKind) -> Result<Vec<Record>, DnsError>;
}

pub struct UdpResolver {
    server: SocketAddr,
}

impl UdpResolver {
    pub fn new(server: SocketAddr) -> Self {
        Self { server }
    }

    /// `host:port` or a bare address (port 53) as given in `TORWACHE_DNS_SERVER`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let with_port = text
            .parse::<SocketAddr>()
            .or_else(|_| text.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, 53)));
        with_port.map(Self::new).map_err(|_| {
            format!("TORWACHE_DNS_SERVER: \"{text}\" is not an address (example: 192.0.2.53)")
        })
    }

    /// The first name server of the system.
    pub fn from_system() -> Result<Self, String> {
        let text = std::fs::read_to_string("/etc/resolv.conf")
            .map_err(|e| format!("/etc/resolv.conf is not readable: {e}"))?;
        text.lines()
            .filter_map(|line| line.strip_prefix("nameserver"))
            .filter_map(|rest| rest.trim().split('%').next())
            .find_map(|address| address.parse::<IpAddr>().ok())
            .map(|ip| Self::new(SocketAddr::new(ip, 53)))
            .ok_or_else(|| "/etc/resolv.conf names no name server".to_string())
    }
}

/// The reason is shown to the operator, so it is German and says nothing about system internals.
fn failed(text: impl std::fmt::Display) -> DnsError {
    DnsError::Failed(text.to_string())
}

fn network(_: std::io::Error) -> DnsError {
    failed("der Name-Server ist über das Netzwerk nicht erreichbar")
}

fn query(name: &str, kind: RecordKind, id: u16) -> Result<Vec<u8>, DnsError> {
    let mut out = Vec::new();
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x0100u16.to_be_bytes()); // recursion desired
    out.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(failed(format!("\"{name}\" ist kein gültiger Name")));
        }
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&kind.code().to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // class IN
    Ok(out)
}

/// A name at `at`, with compression pointers; returns it and the position after it.
fn read_name(packet: &[u8], mut at: usize) -> Result<(String, usize), DnsError> {
    let bad = || failed("die Antwort des Name-Servers ist beschädigt");
    let mut labels: Vec<String> = Vec::new();
    let mut after = None;
    let mut jumps = 0;
    loop {
        let length = *packet.get(at).ok_or_else(bad)? as usize;
        if length == 0 {
            at += 1;
            break;
        }
        if length & 0xC0 == 0xC0 {
            let low = *packet.get(at + 1).ok_or_else(bad)? as usize;
            after.get_or_insert(at + 2);
            jumps += 1;
            if jumps > MAX_POINTERS {
                return Err(bad());
            }
            at = ((length & 0x3F) << 8) | low;
            continue;
        }
        let label = packet.get(at + 1..at + 1 + length).ok_or_else(bad)?;
        labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
        at += 1 + length;
    }
    Ok((labels.join("."), after.unwrap_or(at)))
}

fn parse(packet: &[u8], id: u16) -> Result<(bool, Vec<Record>), DnsError> {
    let bad = || failed("die Antwort des Name-Servers ist beschädigt");
    if packet.len() < 12
        || u16::from_be_bytes([packet[0], packet[1]]) != id
        || packet[2] & 0x80 == 0
    {
        return Err(bad());
    }
    let truncated = packet[2] & 0x02 != 0;
    let code = packet[3] & 0x0F;
    if code != 0 && code != 3 {
        return Err(failed(format!(
            "der Name-Server meldet einen Fehler (Code {code})"
        )));
    }
    let questions = u16::from_be_bytes([packet[4], packet[5]]);
    let answers = u16::from_be_bytes([packet[6], packet[7]]);
    let mut at = 12;
    for _ in 0..questions {
        at = read_name(packet, at)?.1 + 4;
    }
    let mut records = Vec::new();
    for _ in 0..answers {
        let (owner, next) = read_name(packet, at)?;
        let header = packet.get(next..next + 10).ok_or_else(bad)?;
        let kind = u16::from_be_bytes([header[0], header[1]]);
        let length = u16::from_be_bytes([header[8], header[9]]) as usize;
        let data = next + 10;
        let rdata = packet.get(data..data + length).ok_or_else(bad)?;
        match (kind, length) {
            (1, 4) => records.push(Record::A(Ipv4Addr::new(
                rdata[0], rdata[1], rdata[2], rdata[3],
            ))),
            (28, 16) => {
                let octets: [u8; 16] = rdata.try_into().map_err(|_| bad())?;
                records.push(Record::Aaaa(Ipv6Addr::from(octets)));
            }
            (5, _) => records.push(Record::Cname {
                from: owner,
                to: read_name(packet, data)?.0,
            }),
            _ => {}
        }
        at = data + length;
    }
    // NXDOMAIN with a CNAME in the answer: the chain exists, its end does not
    if code == 3 && records.is_empty() {
        return Err(DnsError::NoSuchDomain);
    }
    Ok((truncated, records))
}

impl UdpResolver {
    fn over_udp(&self, question: &[u8]) -> Result<Vec<u8>, DnsError> {
        let local = if self.server.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = UdpSocket::bind(local).map_err(network)?;
        socket.set_read_timeout(Some(TIMEOUT)).map_err(network)?;
        socket.connect(self.server).map_err(network)?;
        socket.send(question).map_err(network)?;
        let mut buffer = vec![0u8; 4096];
        let length = socket.recv(&mut buffer).map_err(|e| match e.kind() {
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => {
                failed("der Name-Server hat nicht rechtzeitig geantwortet")
            }
            _ => network(e),
        })?;
        buffer.truncate(length);
        Ok(buffer)
    }

    fn over_tcp(&self, question: &[u8]) -> Result<Vec<u8>, DnsError> {
        let mut stream = TcpStream::connect_timeout(&self.server, TIMEOUT).map_err(network)?;
        stream.set_read_timeout(Some(TIMEOUT)).map_err(network)?;
        let mut framed = (question.len() as u16).to_be_bytes().to_vec();
        framed.extend_from_slice(question);
        stream.write_all(&framed).map_err(network)?;
        let mut length = [0u8; 2];
        stream.read_exact(&mut length).map_err(network)?;
        let mut packet = vec![0u8; u16::from_be_bytes(length) as usize];
        stream.read_exact(&mut packet).map_err(network)?;
        Ok(packet)
    }
}

impl Resolver for UdpResolver {
    fn lookup(&self, name: &str, kind: RecordKind) -> Result<Vec<Record>, DnsError> {
        let mut random = [0u8; 2];
        getrandom::fill(&mut random).map_err(|_| failed("keine Zufallszahl verfügbar"))?;
        let id = u16::from_be_bytes(random);
        let question = query(name, kind, id)?;
        let (truncated, records) = parse(&self.over_udp(&question)?, id)?;
        if !truncated {
            return Ok(records);
        }
        parse(&self.over_tcp(&question)?, id).map(|(_, records)| records)
    }
}
