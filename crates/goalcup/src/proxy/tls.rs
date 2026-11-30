//! TLS configs and handshake error classes (PRD-03 section 4 points 4 to 6).
//!
//! ALPN prefers HTTP/1.1 (`PreferH1`, the only mode in 1.0): upstream is offered a list built
//! from the client's own offer, and whatever upstream picks is the only protocol offered back to
//! the client, so both legs speak one protocol and bytes pass unchanged. Configs are built once
//! per offer and per chosen protocol, never per connection: three upstream client configs over
//! the Mozilla roots plus the OS store, and three harness-facing server configs sharing the run
//! CA's leaf resolver, which picks the leaf by SNI. A client that sends no SNI gets a config of its
//! own from [`Tls::server_for`], bound to the CONNECT host (section 2). The ring provider is named
//! on every builder (PRD-17 T8).

use crate::proxy::ca::{CaError, RunCa, os_roots, ring_provider};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{WebPkiServerVerifier, verify_server_name};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::server::ResolvesServerCert;
use rustls::{
    AlertDescription, CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct,
    Error, PeerMisbehaved, RootCertStore, ServerConfig, SignatureScheme,
};
use std::fmt;
use std::io;
use std::sync::Arc;
use std::time::Duration;

const H1: &[u8] = b"http/1.1";
const H2: &[u8] = b"h2";

/// How long either leg's TLS handshake may take before it is given up (cr-proxy-4): a stalled
/// upstream becomes a fresh tunnel, a stalled harness a `tls_refused` loss that teaches nothing.
/// It bounds both upstream tries together.
pub const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(60);

/// What upstream is offered, from the client's ALPN list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The client offers `http/1.1`, with or without `h2`: offer `http/1.1` only.
    Http1,
    /// The client offers `h2` and not `http/1.1`: offer `h2` only.
    H2,
    /// The client offers no ALPN: offer none, parse as HTTP/1.1.
    None,
    /// The client offers ALPN with neither: tunnel, GAP `protocol_other` (`alpn_other`).
    Other,
}

/// The `PreferH1` rule of section 4 point 4.
pub fn upstream_offer(client_alpn: &[Vec<u8>]) -> Offer {
    if client_alpn.is_empty() {
        Offer::None
    } else if client_alpn.iter().any(|p| p == H1) {
        Offer::Http1
    } else if client_alpn.iter().any(|p| p == H2) {
        Offer::H2
    } else {
        Offer::Other
    }
}

/// The six configs, built once per boot and shared.
pub struct Tls {
    ca: RunCa,
    up_h1: Arc<ClientConfig>,
    up_h2: Arc<ClientConfig>,
    up_none: Arc<ClientConfig>,
    down_h1: Arc<ServerConfig>,
    down_h2: Arc<ServerConfig>,
    down_none: Arc<ServerConfig>,
}

impl fmt::Debug for Tls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tls").finish_non_exhaustive()
    }
}

impl Tls {
    /// Upstream roots are `webpki-roots`, the OS store and `extra_roots` (a test hook's, or
    /// none). Leaves come from `ca`.
    pub fn new(ca: &RunCa, extra_roots: Vec<CertificateDer<'static>>) -> Tls {
        let roots = upstream_roots(extra_roots);
        let client = |alpn: &[&[u8]]| {
            let mut config = ClientConfig::builder_with_provider(ring_provider())
                .with_safe_default_protocol_versions()
                .expect("the ring provider supports the default TLS versions")
                .with_root_certificates(roots.clone())
                .with_no_client_auth();
            config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
            Arc::new(config)
        };
        let resolver = ca.resolver();
        let server = |alpn: &[u8]| server_config(resolver.clone(), Some(alpn));
        Tls {
            ca: ca.clone(),
            up_h1: client(&[H1]),
            up_h2: client(&[H2]),
            up_none: client(&[]),
            down_h1: server(H1),
            down_h2: server(H2),
            down_none: server_config(resolver.clone(), None),
        }
    }

    /// The upstream config for `offer`; none for [`Offer::Other`], which tunnels.
    pub fn client(&self, offer: Offer) -> Option<Arc<ClientConfig>> {
        match offer {
            Offer::Http1 => Some(self.up_h1.clone()),
            Offer::H2 => Some(self.up_h2.clone()),
            Offer::None => Some(self.up_none.clone()),
            Offer::Other => None,
        }
    }

    /// The harness-facing config offering exactly what upstream chose (`None`: no ALPN), for a
    /// ClientHello that carries SNI.
    pub fn server(&self, chosen_alpn: Option<&[u8]>) -> Arc<ServerConfig> {
        match offered(chosen_alpn) {
            Some(H1) => self.down_h1.clone(),
            Some(_) => self.down_h2.clone(),
            None => self.down_none.clone(),
        }
    }

    /// As [`Tls::server`], for a ClientHello without SNI: the leaf is for `connect_host`. Built
    /// per such connection, which is rare.
    pub fn server_for(
        &self,
        chosen_alpn: Option<&[u8]>,
        connect_host: &str,
    ) -> Result<Arc<ServerConfig>, CaError> {
        let resolver = self.ca.resolver_for(connect_host)?;
        Ok(server_config(resolver, offered(chosen_alpn)))
    }
}

/// The upstream roots: `webpki-roots`, the OS store and `extra` (a test hook's, or none).
fn upstream_roots(extra: Vec<CertificateDer<'static>>) -> Arc<RootCertStore> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    roots.add_parsable_certificates(os_roots());
    roots.add_parsable_certificates(extra);
    Arc::new(roots)
}

/// One blocking handshake on `sock` with the upstream roots: whether it failed on a certificate
/// for `name` they do not trust (an unknown issuer or a bad signature), as a TLS-inspecting
/// tool's is. A certificate for another name, a captive portal's own, is not that.
pub(super) fn untrusted(
    sock: &mut std::net::TcpStream,
    name: ServerName<'static>,
    extra_roots: Vec<CertificateDer<'static>>,
) -> bool {
    let roots = upstream_roots(extra_roots);
    let Ok(verifier) = WebPkiServerVerifier::builder_with_provider(roots, ring_provider()).build()
    else {
        return false;
    };
    let config = ClientConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()
        .expect("the ring provider supports the default TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(NameFirst(verifier)))
        .with_no_client_auth();
    let Ok(mut conn) = ClientConnection::new(Arc::new(config), name) else {
        return false;
    };
    while conn.is_handshaking() {
        if let Err(e) = conn.complete_io(sock) {
            return matches!(
                rustls_error(&e),
                Some(Error::InvalidCertificate(
                    CertificateError::UnknownIssuer | CertificateError::BadSignature
                ))
            );
        }
    }
    false
}

/// The upstream verifier with the name checked first, so a certificate for another name fails on
/// its name, never on its issuer. It never passes what the upstream verifier refuses.
#[derive(Debug)]
struct NameFirst(Arc<WebPkiServerVerifier>);

impl ServerCertVerifier for NameFirst {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        verify_server_name(&ParsedCertificate::try_from(leaf)?, name)?;
        self.0.verify_server_cert(leaf, chain, name, ocsp, now)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.0.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.0.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_verify_schemes()
    }
}

/// What the harness is offered for upstream's choice: `http/1.1` or `h2`, anything else no ALPN.
fn offered(chosen_alpn: Option<&[u8]>) -> Option<&'static [u8]> {
    match chosen_alpn {
        Some(H1) => Some(H1),
        Some(H2) => Some(H2),
        _ => None,
    }
}

/// A harness-facing config offering `alpn` alone, or no ALPN.
fn server_config(resolver: Arc<dyn ResolvesServerCert>, alpn: Option<&[u8]>) -> Arc<ServerConfig> {
    let mut config = ServerConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()
        .expect("the ring provider supports the default TLS versions")
        .with_no_client_auth()
        .with_cert_resolver(resolver);
    config.alpn_protocols = alpn.map(|p| vec![p.to_vec()]).unwrap_or_default();
    Arc::new(config)
}

/// How the harness ended a handshake on our leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// An explicit certificate alert, by its TLS name: the only case refusal learning uses.
    Alert(&'static str),
    /// EOF, reset, timeout or anything else: GAP `tls_refused` with tail `{"alert": false}`,
    /// nothing learned.
    NoAlert,
}

/// Classifies the error of the harness-facing handshake.
pub fn classify_client_handshake(err: &io::Error) -> Refusal {
    let name = match rustls_error(err) {
        Some(Error::AlertReceived(alert)) => match alert {
            AlertDescription::UnknownCA => "unknown_ca",
            AlertDescription::BadCertificate => "bad_certificate",
            AlertDescription::CertificateUnknown => "certificate_unknown",
            AlertDescription::UnsupportedCertificate => "unsupported_certificate",
            AlertDescription::AccessDenied => "access_denied",
            _ => return Refusal::NoAlert,
        },
        _ => return Refusal::NoAlert,
    };
    Refusal::Alert(name)
}

/// Why the upstream handshake failed. Every failure falls back to a working tunnel on a fresh
/// TCP connection (section 1 rule 3), never a dropped harness connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamFail {
    /// Upstream rejected the offered ALPN: a tunnel with `alpn_other`, GAP 14 `protocol_other`.
    AlpnRejected,
    /// The server answered in TLS and the handshake cannot work: a certificate that does not
    /// validate, a client-certificate demand (TLS 1.3 `certificate_required`, or under TLS 1.2
    /// usually `handshake_failure` or `bad_certificate` after our empty certificate), a version
    /// or cipher mismatch. A tunnel with `upstream_untrusted`, GAP 13: the harness then meets the
    /// real server itself, so trust is never lowered.
    Untrusted,
    /// No TLS answer: a reset, an EOF, a timeout. Retried once on a fresh TCP leg; a second
    /// failure is a tunnel with `upstream_handshake_failed`, GAP 16, its kind in the meta.
    Failed(io::ErrorKind),
}

/// Classifies the error of the upstream handshake.
pub fn classify_upstream_handshake(err: &io::Error) -> UpstreamFail {
    match rustls_error(err) {
        Some(
            Error::AlertReceived(AlertDescription::NoApplicationProtocol)
            | Error::PeerMisbehaved(PeerMisbehaved::SelectedUnofferedApplicationProtocol),
        ) => UpstreamFail::AlpnRejected,
        Some(_) => UpstreamFail::Untrusted,
        None => UpstreamFail::Failed(err.kind()),
    }
}

/// The rustls error inside an I/O error, as tokio-rustls and rustls' own streams wrap it.
fn rustls_error(err: &io::Error) -> Option<&Error> {
    err.get_ref()?.downcast_ref::<Error>()
}
