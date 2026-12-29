//! What the net layer sees of rustls. The protocol and its cryptography stay the Rust that
//! experts wrote and checked: `vault` wraps it in a few plain functions, and this calls them.

/// How to make connections. It's made once and never given back.
pub struct ClientConfig(pub usize);
