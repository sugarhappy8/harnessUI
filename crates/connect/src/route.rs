//! Connection route classification (`Lan` vs `Direct`; `Relay` never chosen in Phase 1).
//!
//! Uses the exact same private/CGNAT/link-local/ULA address rules as
//! `agent::endpoint_place` (`net::place`), verified by a shared table test.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use iroh::TransportAddr;
use iroh::endpoint::Connection;
use serde::{Deserialize, Serialize};

/// How a paired computer is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Route {
    /// Same local network (private IPv4, CGNAT 100.64/10, link-local, IPv6 ULA/link-local, or loopback).
    Lan,
    /// Direct UDP connection over another address (never a relay).
    Direct,
    /// Relay route (kept in the type for forward compatibility; never chosen in Phase 1 / OD-11b).
    Relay,
}

impl Route {
    /// Lowercase wire/audit string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lan => "lan",
            Self::Direct => "direct",
            Self::Relay => "relay",
        }
    }

    /// Plain phrase for audit row previews.
    #[must_use]
    pub const fn audit_phrase(self) -> &'static str {
        match self {
            Self::Lan => "on the same network",
            Self::Direct => "over a direct connection",
            Self::Relay => "through a relay",
        }
    }
}

/// True when `ip` is a private, CGNAT (100.64/10), link-local, or IPv6 unique-local address
/// suitable for embedding in a QR payload or LAN mDNS announcement (never public, never
/// unspecified, never loopback).
#[must_use]
pub fn is_lan_advertisable(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_v4_lan(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_v4_lan(mapped);
            }
            is_v6_lan(v6)
        }
    }
}

/// Classifies a peer IP address into `Route::Lan` or `Route::Direct`. Never returns `Route::Relay`.
#[must_use]
pub fn route_for_ip(ip: IpAddr) -> Route {
    match ip {
        IpAddr::V4(v4) => {
            if v4.is_loopback() || v4.is_unspecified() || is_v4_lan(v4) {
                Route::Lan
            } else {
                Route::Direct
            }
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return route_for_ip(IpAddr::V4(mapped));
            }
            if v6.is_loopback() || v6.is_unspecified() || is_v6_lan(v6) {
                Route::Lan
            } else {
                Route::Direct
            }
        }
    }
}

/// Classifies a peer socket address into `Route::Lan` or `Route::Direct`.
#[must_use]
pub fn route_for_socket(addr: SocketAddr) -> Route {
    route_for_ip(addr.ip())
}

/// Reads the route from an iroh connection's currently selected path (falling back to the first
/// open path). Returns `Route::Relay` when the selected path goes through a relay.
#[must_use]
pub fn route_for_connection(conn: &Connection) -> Route {
    let paths = conn.paths();
    let chosen = paths
        .iter()
        .find(|p| p.is_selected())
        .or_else(|| paths.iter().next());
    match chosen.map(|p| p.remote_addr().clone()) {
        Some(TransportAddr::Ip(sock)) => route_for_socket(sock),
        Some(TransportAddr::Relay(_)) => Route::Relay,
        _ => Route::Lan,
    }
}

fn is_v4_lan(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private() || ip.is_link_local() || (a == 100 && (b & 0xc0) == 64)
}

fn is_v6_lan(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_rules_match_agent_endpoint_place() {
        let cases = [
            ("127.0.0.1", Route::Lan, false),
            ("10.0.0.5", Route::Lan, true),
            ("172.16.0.1", Route::Lan, true),
            ("172.31.255.254", Route::Lan, true),
            ("172.15.0.1", Route::Direct, false),
            ("172.32.0.1", Route::Direct, false),
            ("192.168.1.42", Route::Lan, true),
            ("100.64.0.1", Route::Lan, true),
            ("100.127.255.254", Route::Lan, true),
            ("100.63.255.255", Route::Direct, false),
            ("100.128.0.1", Route::Direct, false),
            ("169.254.1.2", Route::Lan, true),
            ("1.1.1.1", Route::Direct, false),
            ("8.8.8.8", Route::Direct, false),
            ("::1", Route::Lan, false),
            ("fc00::1", Route::Lan, true),
            ("fd12:3456::1", Route::Lan, true),
            ("fe80::1", Route::Lan, true),
            ("::ffff:192.168.1.10", Route::Lan, true),
            ("::ffff:8.8.8.8", Route::Direct, false),
            ("2606:4700:4700::1111", Route::Direct, false),
        ];

        for (raw, expected_route, expected_advertisable) in cases {
            let ip: IpAddr = raw.parse().unwrap();
            assert_eq!(route_for_ip(ip), expected_route, "route_for_ip({raw})");
            assert_eq!(
                is_lan_advertisable(ip),
                expected_advertisable,
                "is_lan_advertisable({raw})"
            );
            let url = match ip {
                IpAddr::V4(_) => format!("http://{raw}:8080"),
                IpAddr::V6(_) => format!("http://[{raw}]:8080"),
            };
            let place = agent::endpoint_place(&url);
            let from_agent = match place {
                agent::EndpointPlace::ThisComputer | agent::EndpointPlace::LocalNetwork => {
                    Route::Lan
                }
                agent::EndpointPlace::Internet => Route::Direct,
            };
            assert_eq!(
                route_for_ip(ip),
                from_agent,
                "route_for_ip must agree with agent::endpoint_place for {raw}"
            );
        }
    }
}
