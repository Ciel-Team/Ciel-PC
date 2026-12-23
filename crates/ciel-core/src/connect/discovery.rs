//! Finds phones running Ciel: one mDNS question for `_ciel._tcp.local`, answered directly
//! to our port (Windows already uses the mDNS port and blocks unasked replies), plus the
//! default gateway, which is the phone when using its hotspot or USB tethering. Nothing
//! found is trusted until the key handshake succeeds.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    process::Command,
    time::{Duration, Instant},
};

const SERVICE: &str = "_ciel._tcp.local";
const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const TYPE_A: u16 = 1;
const TYPE_PTR: u16 = 12;
const TYPE_TXT: u16 = 16;
const TYPE_SRV: u16 = 33;
/// The QU bit: "answer me by unicast".
const UNICAST: u16 = 0x8000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The phone's Connect id from its TXT record, unknown for a gateway guess.
    pub id: Option<String>,
    pub name: Option<String>,
    pub host: String,
    pub port: u16,
}

pub fn query(name: &str, kind: u16) -> Vec<u8> {
    let mut packet = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.').filter(|label| !label.is_empty()) {
        packet.push(label.len() as u8);
        packet.extend_from_slice(label.as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&kind.to_be_bytes());
    packet.extend_from_slice(&(UNICAST | 1).to_be_bytes());
    packet
}

fn read_name(packet: &[u8], mut at: usize, depth: u8) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut end = None;
    loop {
        let len = *packet.get(at)? as usize;
        if len == 0 {
            at += 1;
            break;
        }
        if len & 0xc0 == 0xc0 {
            if depth > 10 {
                return None;
            }
            let pointer = ((len & 0x3f) << 8) | *packet.get(at + 1)? as usize;
            end.get_or_insert(at + 2);
            let (rest, _) = read_name(packet, pointer, depth + 1)?;
            if !rest.is_empty() {
                labels.push(rest);
            }
            break;
        }
        if len > 63 {
            return None;
        }
        labels.push(String::from_utf8_lossy(packet.get(at + 1..at + 1 + len)?).into_owned());
        at += 1 + len;
    }
    Some((labels.join("."), end.unwrap_or(at)))
}

fn u16_at(packet: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*packet.get(at)?, *packet.get(at + 1)?]))
}

/// mDNS responders may split PTR, SRV, TXT and address records across packets.
pub struct Records {
    /// What was asked for, such as `_ciel._tcp.local`.
    service: String,
    instances: HashMap<String, String>,
    services: HashMap<String, (u16, String, String)>,
    ids: HashMap<String, String>,
    addresses: HashMap<String, String>,
}

impl Default for Records {
    fn default() -> Self {
        Self::of(SERVICE)
    }
}

impl Records {
    pub fn of(service: &str) -> Self {
        Self {
            service: service.to_owned(),
            instances: HashMap::new(),
            services: HashMap::new(),
            ids: HashMap::new(),
            addresses: HashMap::new(),
        }
    }

    pub fn ingest(&mut self, packet: &[u8], from: &str) {
        let _ = self.read(packet, from);
    }

    fn read(&mut self, packet: &[u8], from: &str) -> Option<()> {
        if packet.len() < 12 || u16_at(packet, 2)? & 0x8000 == 0 {
            return None;
        }
        let counts: Vec<u16> = [4, 6, 8, 10]
            .iter()
            .map(|&at| u16_at(packet, at).unwrap_or(0))
            .collect();
        let mut at = 12;
        for _ in 0..counts[0] {
            at = read_name(packet, at, 0)?.1 + 4;
        }
        let service = self.service.to_lowercase();
        for _ in 0..counts[1] as usize + counts[2] as usize + counts[3] as usize {
            let (name, next) = read_name(packet, at, 0)?;
            let kind = u16_at(packet, next)?;
            let class = u16_at(packet, next + 2)? & 0x7fff;
            let ttl = u32::from_be_bytes(packet.get(next + 4..next + 8)?.try_into().ok()?);
            let len = u16_at(packet, next + 8)? as usize;
            let data = next + 10;
            let body = packet.get(data..data + len)?;
            at = data + len;
            if class != 1 || ttl == 0 {
                continue;
            }
            let key = name.to_lowercase();
            match kind {
                TYPE_PTR if key == service => {
                    let instance = read_name(packet, data, 0)?.0;
                    if instance.to_lowercase().ends_with(&format!(".{service}")) {
                        self.instances.insert(instance.to_lowercase(), instance);
                    }
                }
                TYPE_SRV if len >= 7 => {
                    let port = u16_at(packet, data + 4)?;
                    let target = read_name(packet, data + 6, 0)?.0.to_lowercase();
                    if port != 0 && !target.is_empty() {
                        self.services.insert(key, (port, target, from.to_owned()));
                    }
                }
                TYPE_TXT => {
                    let mut text = 0;
                    while let Some(&len) = body.get(text) {
                        let entry = String::from_utf8_lossy(
                            body.get(text + 1..text + 1 + len as usize)
                                .unwrap_or_default(),
                        );
                        if let Some(id) = entry.strip_prefix("id=") {
                            self.ids.insert(key.clone(), id.to_owned());
                        }
                        text += 1 + len as usize;
                    }
                }
                TYPE_A if len == 4 => {
                    self.addresses.insert(
                        key,
                        Ipv4Addr::new(body[0], body[1], body[2], body[3]).to_string(),
                    );
                }
                _ => {}
            }
        }
        Some(())
    }

    pub fn found(&self) -> Vec<Found> {
        self.instances
            .iter()
            .filter_map(|(key, instance)| {
                let (port, target, from) = self.services.get(key)?;
                Some(Found {
                    id: self.ids.get(key).cloned(),
                    name: Some(instance[..instance.len() - self.service.len() - 1].to_owned()),
                    host: self.addresses.get(target).unwrap_or(from).clone(),
                    port: *port,
                })
            })
            .collect()
    }

    /// The records still missing, to ask again for.
    fn missing(&self) -> Vec<(String, u16)> {
        let mut out = Vec::new();
        for (key, instance) in &self.instances {
            match self.services.get(key) {
                None => out.push((instance.clone(), TYPE_SRV)),
                Some((_, target, _)) if !self.addresses.contains_key(target) => {
                    out.push((target.clone(), TYPE_A))
                }
                _ => {}
            }
            if !self.ids.contains_key(key) {
                out.push((instance.clone(), TYPE_TXT));
            }
        }
        out
    }
}

/// Asks the network and keeps what answers within `wait`.
// shortcut: asks on the default network only. Ask on every network if a second one (such
// as a VPN) hides phones.
pub fn browse(wait: Duration) -> Vec<Found> {
    browse_for(SERVICE, wait)
}

/// The same for any service on the network.
pub fn browse_for(service: &str, wait: Duration) -> Vec<Found> {
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return Vec::new();
    };
    let _ = socket.set_multicast_ttl_v4(255);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(100)));
    let group = SocketAddr::from((GROUP, 5353));
    let ask = query(service, TYPE_PTR);
    let mut records = Records::of(service);
    let (started, mut asked) = (Instant::now(), Instant::now());
    let _ = socket.send_to(&ask, group);
    let mut buffer = [0u8; 9000];
    while started.elapsed() < wait {
        if asked.elapsed() >= Duration::from_millis(300) {
            asked = Instant::now();
            // Sent twice: the first packet on a new connection is often lost.
            let _ = socket.send_to(&ask, group);
            for (name, kind) in records.missing() {
                let _ = socket.send_to(&query(&name, kind), group);
            }
        }
        if let Ok((len, from)) = socket.recv_from(&mut buffer) {
            records.ingest(&buffer[..len], &from.ip().to_string());
        }
    }
    records.found()
}

/// The default gateways, from Windows' routing table: the phone, on a hotspot or tether.
pub fn gateways() -> Vec<String> {
    let mut route = Command::new("route");
    route.args(["print", "-4", "0.0.0.0"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        route.creation_flags(0x0800_0000);
    }
    let table = route
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    read_gateways(&table)
}

pub fn read_gateways(table: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in table.lines() {
        let columns: Vec<&str> = line.split_whitespace().collect();
        if let ["0.0.0.0", "0.0.0.0", gateway, ..] = columns[..]
            && gateway
                .parse::<Ipv4Addr>()
                .is_ok_and(|ip| !ip.is_loopback() && !ip.is_unspecified())
            && !out.iter().any(|known| known == gateway)
        {
            out.push(gateway.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone's answer: PTR, SRV, TXT and A, with names pointing back at earlier ones.
    fn answer() -> Vec<u8> {
        let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, 4, 0, 0, 0, 0];
        let name = |packet: &mut Vec<u8>, text: &str| {
            for label in text.split('.') {
                packet.push(label.len() as u8);
                packet.extend_from_slice(label.as_bytes());
            }
            packet.push(0);
        };
        let record = |packet: &mut Vec<u8>, kind: u16, data: &[u8]| {
            packet.extend_from_slice(&kind.to_be_bytes());
            packet.extend_from_slice(&[0x80, 1, 0, 0, 0, 120]);
            packet.extend_from_slice(&(data.len() as u16).to_be_bytes());
            packet.extend_from_slice(data);
        };
        name(&mut packet, "_ciel._tcp.local");
        let mut instance = vec![5];
        instance.extend_from_slice(b"Pixel");
        instance.extend_from_slice(&[0xc0, 12]);
        record(&mut packet, TYPE_PTR, &instance);
        let instance_at = packet.len() - instance.len();
        packet.extend_from_slice(&[0xc0, instance_at as u8]);
        let mut srv = vec![0, 0, 0, 0, 0xb8, 0x7f];
        srv.extend_from_slice(&[5]);
        srv.extend_from_slice(b"pixel");
        srv.extend_from_slice(&[5]);
        srv.extend_from_slice(b"local");
        srv.push(0);
        record(&mut packet, TYPE_SRV, &srv);
        let target_at = packet.len() - srv.len() + 6;
        packet.extend_from_slice(&[0xc0, instance_at as u8]);
        record(&mut packet, TYPE_TXT, b"\x09id=abc123");
        packet.extend_from_slice(&[0xc0, target_at as u8]);
        record(&mut packet, TYPE_A, &[192, 168, 1, 42]);
        packet
    }

    #[test]
    fn a_phone_is_read_from_its_records() {
        let mut records = Records::default();
        records.ingest(&answer(), "10.0.0.9");
        assert_eq!(
            records.found(),
            [Found {
                id: Some("abc123".into()),
                name: Some("Pixel".into()),
                host: "192.168.1.42".into(),
                port: 47231
            }]
        );
        assert!(records.missing().is_empty());
    }

    #[test]
    fn the_gateway_is_read_off_the_route_table() {
        let table = "Network Destination        Netmask          Gateway       Interface  Metric\n          0.0.0.0          0.0.0.0     192.168.43.1   192.168.43.20     35\n";
        assert_eq!(read_gateways(table), ["192.168.43.1"]);
        assert_eq!(query("_ciel._tcp.local", TYPE_PTR).len(), 12 + 18 + 4);
    }
}
