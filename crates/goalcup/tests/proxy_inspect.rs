//! G141 (owner, 29 Nov 2026): `goalcup setup` and `goalcup start` refuse a network that inspects
//! TLS, instead of a run that records none of the agent's calls. One handshake to a model host:
//! a certificate for that host the upstream roots do not trust refuses, and nothing else does.

mod common;

use common::pki::HTTP11;
use common::upstream::{Script, Upstream};
use goalcup::proxy::inspected_network;
use std::net::SocketAddr;
use std::path::Path;

/// The first host of `connectors/model-hosts.toml`, which the probe tries.
const HOST: &str = "api.anthropic.com";

/// Points the probe of `HOST` at `addr`, trusting `roots` too.
fn point(addr: SocketAddr, roots: Option<&Path>) {
    // SAFETY: nextest runs each test in its own process; set before the probe reads them.
    unsafe {
        std::env::set_var("GOALCUP_TEST_UPSTREAM", format!("{HOST}={addr}"));
        if let Some(roots) = roots {
            std::env::set_var("GOALCUP_TEST_EXTRA_ROOTS", roots);
        }
    }
}

fn tls(names: &[&str]) -> Upstream {
    Upstream::start(Script::ok(b"").with_tls(names, &[HTTP11]))
}

/// A certificate for the host from a CA the roots do not hold, as an inspecting tool shows it.
#[test]
fn an_untrusted_certificate_for_the_host_refuses() {
    let up = tls(&[HOST]);
    point(up.addr(), None);
    let refusal = inspected_network().expect("an inspected network is refused");
    assert!(
        refusal.starts_with("Something on this computer or network inspects encrypted traffic"),
        "{refusal}"
    );
}

/// The same server with its CA among the roots is a normal network.
#[test]
fn a_trusted_certificate_is_no_refusal() {
    let up = tls(&[HOST]);
    let dir = tempfile::tempdir().unwrap();
    point(up.addr(), Some(&up.pki().roots_file(dir.path())));
    assert_eq!(inspected_network(), None);
}

/// Nothing listening (offline, or 443 blocked): other checks own it.
#[test]
fn a_closed_port_is_no_refusal() {
    let (_held, addr) = common::ports::refusing();
    point(addr, None);
    assert_eq!(inspected_network(), None);
}

/// A captive portal answers with its own certificate, for its own name: no refusal.
#[test]
fn a_captive_portals_certificate_is_no_refusal() {
    let up = tls(&["portal.example.net"]);
    point(up.addr(), None);
    assert_eq!(inspected_network(), None);
}
