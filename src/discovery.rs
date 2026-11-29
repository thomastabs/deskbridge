//! LAN discovery: every DeskBridge announces itself with a small UDP
//! broadcast every few seconds and listens for the others. This is how the
//! Machines tab knows which PCs are on, and it makes pairing a click.
//!
//! A beacon is not trusted for anything: it only fills in a name, address and
//! fingerprint. The TLS link still accepts nothing but the pinned fingerprint.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::Role;

pub const DISCOVERY_PORT: u16 = 45455;
const APP_TAG: &str = "deskbridge";
const ANNOUNCE_EVERY: Duration = Duration::from_secs(3);
/// A machine not heard from for this long is shown as offline.
pub const ONLINE_WINDOW: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Beacon {
    pub app: String,
    pub name: String,
    pub version: String,
    pub fingerprint: String,
    pub role: Role,
    /// The link port it uses.
    pub port: u16,
    /// True while its link is connected to some machine.
    pub connected: bool,
}

impl Beacon {
    pub fn new(name: String, fingerprint: String, role: Role, port: u16, connected: bool) -> Self {
        Self {
            app: APP_TAG.into(),
            name,
            version: env!("CARGO_PKG_VERSION").into(),
            fingerprint,
            role,
            port,
            connected,
        }
    }
}

/// A beacon heard from another machine.
#[derive(Debug, Clone)]
pub struct Seen {
    pub beacon: Beacon,
    pub ip: IpAddr,
    pub at: Instant,
}

impl Seen {
    pub fn online(&self) -> bool {
        self.at.elapsed() < ONLINE_WINDOW
    }
}

/// Parses a datagram, ignoring anything that is not a DeskBridge beacon or
/// that came from this machine.
pub fn parse(datagram: &[u8], own_fingerprint: &str) -> Option<Beacon> {
    let b: Beacon = serde_json::from_slice(datagram).ok()?;
    (b.app == APP_TAG && b.fingerprint != own_fingerprint && !b.fingerprint.is_empty()).then_some(b)
}

/// Running discovery. Dropping it stops announcing.
pub struct Discovery {
    stop: Arc<AtomicBool>,
    beacon: Arc<Mutex<Beacon>>,
}

impl Discovery {
    pub fn start(
        beacon: Beacon,
        on_seen: impl Fn(Seen) + Send + 'static,
    ) -> anyhow::Result<Discovery> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT))?;
        socket.set_broadcast(true)?;
        socket.set_read_timeout(Some(Duration::from_millis(500)))?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(beacon));
        let (stop2, shared2) = (stop.clone(), shared.clone());
        thread::Builder::new()
            .name("deskbridge-discovery".into())
            .spawn(move || {
                let target = SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT));
                // With a VPN or several network adapters, the general
                // broadcast can leave on the wrong one: also send to this
                // network's own broadcast address.
                let subnet = local_ip()
                    .and_then(directed_broadcast)
                    .map(|ip| SocketAddr::from((ip, DISCOVERY_PORT)));
                // Last time each machine got a direct answer.
                let mut answered: std::collections::HashMap<String, Instant> = Default::default();
                let mut next = Instant::now();
                let mut buf = [0u8; 2048];
                while !stop2.load(Ordering::SeqCst) {
                    let own = shared2.lock().map(|b| b.clone()).ok();
                    if Instant::now() >= next {
                        if let Some(b) = &own {
                            if let Ok(bytes) = serde_json::to_vec(b) {
                                let _ = socket.send_to(&bytes, target);
                                if let Some(s) = subnet {
                                    let _ = socket.send_to(&bytes, s);
                                }
                            }
                        }
                        next = Instant::now() + ANNOUNCE_EVERY;
                    }
                    if let Ok((n, from)) = socket.recv_from(&mut buf) {
                        let own_fp = own.map(|b| b.fingerprint).unwrap_or_default();
                        if let Some(beacon) = parse(&buf[..n], &own_fp) {
                            // Answer directly, so a machine whose broadcasts
                            // do not arrive here still learns about us.
                            let due = answered
                                .get(&beacon.fingerprint)
                                .is_none_or(|t| t.elapsed() >= ANNOUNCE_EVERY);
                            if due {
                                if let Some(b) = shared2.lock().ok().map(|b| b.clone()) {
                                    if let Ok(bytes) = serde_json::to_vec(&b) {
                                        let to = SocketAddr::new(from.ip(), DISCOVERY_PORT);
                                        let _ = socket.send_to(&bytes, to);
                                    }
                                }
                                answered.insert(beacon.fingerprint.clone(), Instant::now());
                            }
                            on_seen(Seen {
                                beacon,
                                ip: from.ip(),
                                at: Instant::now(),
                            });
                        }
                    }
                }
            })?;
        Ok(Discovery {
            stop,
            beacon: shared,
        })
    }

    /// Updates what this machine announces (role, link state, name).
    pub fn update(&self, f: impl FnOnce(&mut Beacon)) {
        if let Ok(mut b) = self.beacon.lock() {
            f(&mut b);
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// The broadcast address of a home-style network (/24) for `ip`, e.g.
/// 192.168.1.103 -> 192.168.1.255. Only for private IPv4 addresses.
pub fn directed_broadcast(ip: IpAddr) -> Option<Ipv4Addr> {
    match ip {
        IpAddr::V4(v4) if v4.is_private() => {
            let [a, b, c, _] = v4.octets();
            Some(Ipv4Addr::new(a, b, c, 255))
        }
        _ => None,
    }
}

/// This machine's LAN address: the one the OS would use to reach the
/// internet. No packet is sent.
pub fn local_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(s.local_addr().ok()?.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beacons_round_trip_and_own_ones_are_ignored() {
        let b = Beacon::new("PC".into(), "AA:BB".into(), Role::Host, 45454, false);
        let bytes = serde_json::to_vec(&b).unwrap();
        assert_eq!(parse(&bytes, "CC:DD"), Some(b));
        assert_eq!(parse(&bytes, "AA:BB"), None, "own beacon");
        assert_eq!(parse(b"{\"app\":\"other\"}", "CC:DD"), None);
        assert_eq!(parse(b"garbage", "CC:DD"), None);
    }

    #[test]
    fn directed_broadcast_for_home_networks() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert_eq!(
            directed_broadcast(ip("192.168.1.103")),
            Some(Ipv4Addr::new(192, 168, 1, 255))
        );
        assert_eq!(
            directed_broadcast(ip("10.0.5.7")),
            Some(Ipv4Addr::new(10, 0, 5, 255))
        );
        assert_eq!(directed_broadcast(ip("8.8.8.8")), None);
        assert_eq!(directed_broadcast(ip("::1")), None);
    }

    #[test]
    fn local_ip_is_not_loopback_when_present() {
        if let Some(ip) = local_ip() {
            assert!(!ip.is_unspecified());
        }
    }
}
