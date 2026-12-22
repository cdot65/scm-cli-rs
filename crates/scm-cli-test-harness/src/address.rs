//! Decides whether a socket address stays on this machine.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use nix::libc;

/// What the child asked the kernel to do with the address.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Connect,
    Send,
}

/// Returns a description of the destination in `address`, a raw `sockaddr`, or `None` if it is
/// allowed. An address that cannot be read is not allowed.
pub(crate) fn refused(address: &[u8], usage: Use) -> Option<String> {
    let Some(family) = array(address, 0).map(u16::from_ne_bytes) else {
        return Some("an unreadable address".to_owned());
    };
    let port = array(address, 2).map(u16::from_be_bytes);
    let ip = match i32::from(family) {
        // Connecting to no family only undoes an earlier connection. Sending to it means IPv4.
        libc::AF_UNSPEC if usage == Use::Connect => return None,
        // Messages to the kernel itself, which the C library uses to list network interfaces.
        libc::AF_NETLINK => return None,
        libc::AF_INET | libc::AF_UNSPEC => {
            array::<4>(address, 4).map(|octets| IpAddr::V4(Ipv4Addr::from(octets)))
        }
        libc::AF_INET6 => {
            array::<16>(address, 8).map(|octets| Ipv6Addr::from(octets).to_canonical())
        }
        libc::AF_UNIX => {
            let path = String::from_utf8_lossy(&address[2..]);
            let path = path.trim_matches('\0').escape_debug();
            return Some(format!("Unix socket {path}"));
        }
        family => return Some(format!("an address of family {family}")),
    };
    match (ip, port) {
        (Some(ip), Some(53)) if ip.is_loopback() => Some(format!("the name server at {ip}")),
        (Some(ip), Some(_)) if ip.is_loopback() => None,
        (Some(IpAddr::V4(ip)), Some(port)) => Some(format!("{ip}:{port}")),
        (Some(IpAddr::V6(ip)), Some(port)) => Some(format!("[{ip}]:{port}")),
        _ => Some("an unreadable address".to_owned()),
    }
}

/// The `N` bytes at `offset`, if they are there.
pub(crate) fn array<const N: usize>(bytes: &[u8], offset: usize) -> Option<[u8; N]> {
    bytes.get(offset..offset.checked_add(N)?)?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(ip: [u8; 4], port: u16) -> Vec<u8> {
        let mut address = (libc::AF_INET as u16).to_ne_bytes().to_vec();
        address.extend(port.to_be_bytes());
        address.extend(ip);
        address.resize(16, 0);
        address
    }

    fn v6(ip: &str, port: u16) -> Vec<u8> {
        let mut address = (libc::AF_INET6 as u16).to_ne_bytes().to_vec();
        address.extend(port.to_be_bytes());
        address.extend([0; 4]);
        address.extend(ip.parse::<Ipv6Addr>().unwrap().octets());
        address.resize(28, 0);
        address
    }

    fn family(family: i32) -> Vec<u8> {
        let mut address = (family as u16).to_ne_bytes().to_vec();
        address.resize(16, 0);
        address
    }

    #[test]
    fn loopback_is_allowed() {
        for address in [
            v4([127, 0, 0, 1], 443),
            v4([127, 9, 9, 9], 1),
            v6("::1", 443),
            v6("::ffff:127.0.0.1", 443),
        ] {
            assert_eq!(refused(&address, Use::Connect), None);
            assert_eq!(refused(&address, Use::Send), None);
        }
    }

    #[test]
    fn other_addresses_are_refused() {
        for (address, expected) in [
            (v4([192, 0, 2, 1], 443), "192.0.2.1:443"),
            (v4([0, 0, 0, 0], 80), "0.0.0.0:80"),
            (v4([128, 0, 0, 1], 80), "128.0.0.1:80"),
            (v6("2001:db8::1", 443), "[2001:db8::1]:443"),
            (v6("::ffff:192.0.2.1", 443), "192.0.2.1:443"),
            (v6("::", 443), "[::]:443"),
        ] {
            assert_eq!(refused(&address, Use::Connect).as_deref(), Some(expected));
            assert_eq!(refused(&address, Use::Send).as_deref(), Some(expected));
        }
    }

    #[test]
    fn name_servers_on_this_machine_are_refused() {
        assert!(refused(&v4([127, 0, 0, 53], 53), Use::Send).is_some());
        assert!(refused(&v6("::1", 53), Use::Connect).is_some());
        let mut socket = (libc::AF_UNIX as u16).to_ne_bytes().to_vec();
        socket.extend(b"/run/resolver\0");
        assert_eq!(
            refused(&socket, Use::Connect).as_deref(),
            Some("Unix socket /run/resolver")
        );
    }

    #[test]
    fn only_harmless_uses_of_other_families_are_allowed() {
        assert_eq!(refused(&family(libc::AF_NETLINK), Use::Send), None);
        assert_eq!(refused(&family(libc::AF_UNSPEC), Use::Connect), None);
        assert!(refused(&family(libc::AF_UNSPEC), Use::Send).is_some());
        assert!(refused(&family(libc::AF_PACKET), Use::Send).is_some());
    }

    #[test]
    fn addresses_cut_short_are_refused() {
        assert!(refused(&[], Use::Connect).is_some());
        assert!(refused(&v4([127, 0, 0, 1], 443)[..6], Use::Connect).is_some());
        assert!(refused(&v6("::1", 443)[..20], Use::Connect).is_some());
    }
}
