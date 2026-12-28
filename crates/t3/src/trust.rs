//! What makes a connection to a T3 server safe enough. `xtask` asks before it connects or signs in.
use core::net::{IpAddr, Ipv4Addr};
use serde_json::Value;

/// Addresses that Tailscale gives out: 100.64.0.0/10. It encrypts everything.
pub fn tailscale(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64
}

/// Whether to connect to this address. What isn't encrypted may only go to where nobody can read
/// along: this computer itself, or through Tailscale.
pub fn may_reach(encrypted: bool, ip: IpAddr) -> bool {
    encrypted || ip.is_loopback() || matches!(ip, IpAddr::V4(ip) if tailscale(ip))
}

/// The token that a T3 server answered with, if it's worthless without our key.
pub fn bound(answer: &Value) -> Option<&str> {
    let to_key = answer["token_type"].as_str().is_some_and(|k| k.eq_ignore_ascii_case("dpop"));
    answer["access_token"].as_str().filter(|_| to_key)
}
