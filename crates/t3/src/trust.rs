//! What makes a connection to a T3 server safe enough. `xtask` asks before it connects or signs in.
use core::net::{IpAddr, Ipv4Addr};
use fos_json::Value;

/// Addresses that Tailscale gives out: 100.64.0.0/10. It encrypts everything.
fn tailscale(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64
}

/// Whether to connect to this address. What isn't encrypted may only go to where nobody can read
/// along: this computer itself, or through Tailscale.
pub fn may_reach(encrypted: bool, ip: IpAddr) -> bool {
    encrypted || ip.is_loopback() || matches!(ip, IpAddr::V4(ip) if tailscale(ip))
}

/// Whether what someone wrote as a T3 server's name or address can be such a place. A name can get
/// another meaning, so where it leads is asked again each time, with `may_reach`.
pub fn may_name(encrypted: bool, host: &str) -> bool {
    match host.parse() {
        Ok(ip) => may_reach(encrypted, ip),
        Err(_) => encrypted || host == "localhost" || host.ends_with(".ts.net"),
    }
}

/// The token that a T3 server answered with, if it's worthless without our key.
pub fn bound(answer: &Value) -> Option<&str> {
    let to_key = answer["token_type"].as_str().is_some_and(|k| k.eq_ignore_ascii_case("dpop"));
    answer["access_token"].as_str().filter(|_| to_key)
}
