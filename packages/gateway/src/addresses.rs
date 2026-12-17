//! Section 9 address list: LAN IPv4, one Tailscale address, configured hosts,
//! then the tunnel. At most six; LAN entries are dropped first so the
//! reachable-from-anywhere entries survive.

use std::ffi::CStr;
use std::net::{IpAddr, Ipv4Addr};
use wrapper_protocol::{MAX_ADDRESSES, canonical_address};

pub(crate) type Interfaces = fn() -> Vec<(String, Ipv4Addr)>;

/// Container and VM bridges carry RFC 1918 addresses no other device can reach.
const VIRTUAL: [&str; 12] = [
    "docker", "br-", "veth", "virbr", "vboxnet", "vmnet", "cni", "flannel", "kube", "podman",
    "lxc", "lxd",
];

/// IPv4 addresses of interfaces that are up and running, loopback excluded.
pub(crate) fn system_interfaces() -> Vec<(String, Ipv4Addr)> {
    let mut out = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs allocates a list that is only read here and freed
    // once below; every pointer is checked for null before use.
    unsafe {
        if libc::getifaddrs(&mut head) != 0 {
            return out;
        }
        let wanted = (libc::IFF_UP | libc::IFF_RUNNING) as libc::c_uint;
        let mut cursor = head;
        while let Some(entry) = cursor.as_ref() {
            cursor = entry.ifa_next;
            let flags: libc::c_uint = entry.ifa_flags;
            if entry.ifa_addr.is_null()
                || entry.ifa_name.is_null()
                || flags & wanted != wanted
                || flags & libc::IFF_LOOPBACK as libc::c_uint != 0
                || i32::from((*entry.ifa_addr).sa_family) != libc::AF_INET
            {
                continue;
            }
            let addr = &*entry.ifa_addr.cast::<libc::sockaddr_in>();
            let ip = Ipv4Addr::from(u32::from_be(addr.sin_addr.s_addr));
            let name = CStr::from_ptr(entry.ifa_name)
                .to_string_lossy()
                .into_owned();
            out.push((name, ip));
        }
        libc::freeifaddrs(head);
    }
    out
}

fn tailscale(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && b & 0xc0 == 64
}

pub(crate) fn collect(
    bind: IpAddr,
    port: u16,
    interfaces: &[(String, Ipv4Addr)],
    hosts: &[String],
    tunnel: Option<&str>,
) -> Vec<String> {
    let mut lan = Vec::new();
    let mut tail: Vec<String> = Vec::new();
    let mut ts = None;
    if !bind.is_loopback() {
        for (name, ip) in interfaces {
            let reachable = match bind {
                IpAddr::V4(b) => b.is_unspecified() || b == *ip,
                IpAddr::V6(b) => b.is_unspecified(),
            };
            if !reachable {
                continue;
            }
            if tailscale(*ip) {
                ts.get_or_insert_with(|| format!("ws://{ip}:{port}"));
            } else if ip.is_private() && !VIRTUAL.iter().any(|p| name.starts_with(p)) {
                lan.push(format!("ws://{ip}:{port}"));
            }
        }
    }
    tail.extend(ts);
    tail.extend(hosts.iter().filter_map(|h| canonical_address(h).ok()));
    tail.extend(tunnel.and_then(|t| canonical_address(t).ok()));
    let mut unique: Vec<String> = Vec::new();
    for a in tail {
        if !unique.contains(&a) {
            unique.push(a);
        }
    }
    if unique.len() > MAX_ADDRESSES {
        unique.drain(..unique.len() - MAX_ADDRESSES);
    }
    let mut out: Vec<String> = Vec::new();
    for a in lan {
        if out.len() + unique.len() >= MAX_ADDRESSES {
            break;
        }
        if !unique.contains(&a) && !out.contains(&a) {
            out.push(a);
        }
    }
    out.extend(unique);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(name: &str, ip: &str) -> (String, Ipv4Addr) {
        (name.into(), ip.parse().unwrap())
    }

    const ANY: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

    #[test]
    fn order_is_lan_tailscale_hosts_tunnel() {
        let ifaces = [
            iface("en0", "192.168.1.20"),
            iface("utun4", "100.101.102.103"),
            iface("docker0", "172.17.0.1"),
            iface("en5", "8.8.8.8"),
        ];
        let hosts = ["WSS://My.Host.example/".to_owned(), "not an address".into()];
        assert_eq!(
            collect(
                ANY,
                9727,
                &ifaces,
                &hosts,
                Some("wss://abc-def.trycloudflare.com")
            ),
            [
                "ws://192.168.1.20:9727",
                "ws://100.101.102.103:9727",
                "wss://my.host.example",
                "wss://abc-def.trycloudflare.com",
            ]
        );
    }

    #[test]
    fn caps_at_six_dropping_lan_first() {
        let ifaces: Vec<_> = (1..=8)
            .map(|i| iface(&format!("en{i}"), &format!("10.0.0.{i}")))
            .collect();
        let out = collect(
            ANY,
            1,
            &ifaces,
            &["wss://h.example".into()],
            Some("wss://t-t.trycloudflare.com"),
        );
        assert_eq!(out.len(), 6);
        assert_eq!(out[4..], ["wss://h.example", "wss://t-t.trycloudflare.com"]);
    }

    #[test]
    fn bind_limits_what_is_advertised() {
        let ifaces = [iface("en0", "10.0.0.1"), iface("en1", "10.0.0.2")];
        let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
        assert!(collect(loopback, 1, &ifaces, &[], None).is_empty());
        let one: IpAddr = "10.0.0.2".parse().unwrap();
        assert_eq!(collect(one, 1, &ifaces, &[], None), ["ws://10.0.0.2:1"]);
    }

    #[test]
    fn system_interfaces_do_not_crash() {
        for (_, ip) in system_interfaces() {
            assert!(!ip.is_loopback());
        }
    }
}
