//! Wake-on-LAN: a "magic packet" broadcast that wakes a sleeping or powered-off
//! PC whose network card has wake-on-LAN enabled (usually wired Ethernet).

use std::net::{Ipv4Addr, UdpSocket};

/// Accepts `AA:BB:CC:DD:EE:FF`, `AA-BB-...` or `AABBCCDDEEFF`.
pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return None;
    }
    let mut mac = [0u8; 6];
    for (i, b) in mac.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(mac)
}

/// Six 0xFF bytes followed by the MAC address sixteen times.
pub fn magic_packet(mac: [u8; 6]) -> Vec<u8> {
    let mut p = vec![0xFF; 6];
    for _ in 0..16 {
        p.extend_from_slice(&mac);
    }
    p
}

pub fn wake(mac: &str) -> anyhow::Result<()> {
    let mac = parse_mac(mac).ok_or_else(|| anyhow::anyhow!("\"{mac}\" is not a MAC address"))?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    let packet = magic_packet(mac);
    for port in [9, 7] {
        socket.send_to(&packet, (Ipv4Addr::BROADCAST, port))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macs_parse_in_common_formats() {
        let mac = [0xAA, 0xBB, 0xCC, 0x01, 0x02, 0x03];
        assert_eq!(parse_mac("AA:BB:CC:01:02:03"), Some(mac));
        assert_eq!(parse_mac("aa-bb-cc-01-02-03"), Some(mac));
        assert_eq!(parse_mac("AABBCC010203"), Some(mac));
        assert_eq!(parse_mac("AA:BB:CC"), None);
    }

    #[test]
    fn magic_packet_layout() {
        let p = magic_packet([1, 2, 3, 4, 5, 6]);
        assert_eq!(p.len(), 6 + 16 * 6);
        assert_eq!(&p[..6], &[0xFF; 6]);
        assert_eq!(&p[6..12], &[1, 2, 3, 4, 5, 6]);
        assert_eq!(&p[p.len() - 6..], &[1, 2, 3, 4, 5, 6]);
    }
}
