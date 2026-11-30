//! The local recording proxy (PRD-03). The harness reaches its model hosts through
//! `HTTPS_PROXY=http://127.0.0.1:<port>`; for a listed host the proxy ends TLS with a leaf from the
//! run CA, opens its own TLS leg upstream and passes the plaintext through unchanged. Each direction
//! relays first and records second: a chunk is written to the other side before the same bytes go
//! to that connection's passive parser, which hands them to the recorder (seam S1) and never makes
//! the relay wait. Anything that cannot be decrypted or parsed still passes, as a tunnel with a
//! named GAP.
//!
//! [`serve`] owns the accept loop and the per-connection flow of section 1: the CONNECT head, the
//! upstream TCP leg (before the `200`, so an unreachable target is a `502` and a server-first
//! protocol can win the first-bytes race), the ClientHello, the decision, then a tunnel or both
//! TLS legs (upstream first, so a bad upstream certificate is never laundered into our leaf) and
//! the pump with a parser: [`h2::H2`] when TLS chose `h2`, else [`http1::Http1`].

pub mod ca;
pub mod connect;
pub mod decode;
pub mod h2;
pub mod hosts;
pub mod http1;
pub mod pump;
pub mod tls;
pub mod tunnel;
pub mod ws;

use crate::connector::{Decision, HostList, Kind, Source};
use crate::pipeline::{EndReason, Mono, OpenFlags, Recorder, StreamHandle, StreamKind, fds};
use bytes::Bytes;
use ca::RunCa;
use connect::{First, Hello, NoHead, PrefixedIo, RefusalNotes, fingerprint_hex16};
use hosts::Hosts;
use pump::{Parser, Pumped};
use rustls::pki_types::{CertificateDer, ServerName};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::task::{Context, Poll};
use std::time::Duration;
use tls::{Offer, Refusal, Tls, UpstreamFail};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tunnel::{ConnMeta, TunnelConn};

/// Relay threads (rule 6): TLS, framing and decoding only.
pub const RELAY_THREADS: usize = 2;
/// The pause while `may_accept()` is false, and after a failed `accept` (rule 7).
const PAUSE: Duration = Duration::from_millis(10);

/// What one recorder boot hands the proxy (PRD-00 S8).
pub struct ProxyCtx {
    pub recorder: Recorder,
    pub hosts: HostList,
    pub ca: RunCa,
    /// A null recorder boot: relay without parsing, since nothing is recorded.
    pub null: bool,
}

/// The running proxy. Dropping it stops accepting at once, then shuts the runtime down, which
/// drops every connection; the listen socket stays open in the watchdog, so the next boot's
/// [`serve`] on a clone of it serves the backlog.
pub struct ProxyHandle {
    rt: Option<tokio::runtime::Runtime>,
    quiet: Arc<AtomicU64>,
    stop: Option<oneshot::Sender<()>>,
    stopped: mpsc::Receiver<()>,
}

impl ProxyHandle {
    /// The `Recorder::now()` of the last byte any relay moved (at first, the boot). An open but
    /// silent connection never moves it (section 10).
    pub fn quiet_since(&self) -> Mono {
        Mono(self.quiet.load(Relaxed))
    }
}

impl Drop for ProxyHandle {
    fn drop(&mut self) {
        // The accept loop drops this boot's listener before the runtime goes, so a connection
        // arriving now waits in the backlog for the next boot instead of being taken and cut.
        drop(self.stop.take());
        let _ = self.stopped.recv_timeout(Duration::from_secs(1));
        if let Some(rt) = self.rt.take() {
            rt.shutdown_background();
        }
    }
}

/// One boot's shared state.
struct Boot {
    rec: Recorder,
    hosts: Hosts,
    tls: Tls,
    flags: tunnel::Flags,
    notes: RefusalNotes,
    quiet: Arc<AtomicU64>,
    /// `GOALCUP_TEST_UPSTREAM`; always empty without `test-hooks`.
    upstream: HashMap<String, SocketAddr>,
    /// Either leg's TLS handshake deadline: [`tls::HANDSHAKE_DEADLINE`] outside tests.
    handshake: Duration,
    /// [`ProxyCtx::null`]: no parser runs.
    null: bool,
}

/// Accepts on the inherited `listener` (it binds nothing) on a runtime of its own with
/// [`RELAY_THREADS`] workers, and returns at once.
pub fn serve(listener: std::net::TcpListener, ctx: ProxyCtx) -> ProxyHandle {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(RELAY_THREADS)
        .thread_name("goalcup-relay")
        .enable_all()
        .build()
        .expect("the relay runtime starts");
    let hooks = test_hooks();
    let quiet = Arc::new(AtomicU64::new(ctx.recorder.now().ns()));
    let boot = Arc::new(Boot {
        hosts: Hosts::new(ctx.hosts),
        tls: Tls::new(&ctx.ca, hooks.roots),
        flags: tunnel::Flags::default(),
        notes: RefusalNotes::default(),
        quiet: quiet.clone(),
        upstream: hooks.upstream,
        handshake: hooks.handshake,
        null: ctx.null,
        rec: ctx.recorder,
    });
    let _ = listener.set_nonblocking(true);
    let listener = {
        let _in = rt.enter();
        TcpListener::from_std(listener).expect("the listen socket joins the runtime")
    };
    let (stop, mut stop_rx) = oneshot::channel::<()>();
    let (done, stopped) = mpsc::channel::<()>();
    rt.spawn(async move {
        let _done = done;
        loop {
            tokio::select! {
                _ = &mut stop_rx => return,
                next = next_conn(&listener, &boot.rec) => if let Some(client) = next {
                    // A panic in one connection ends its task only.
                    tokio::spawn(connection(boot.clone(), client, Admitted::new()));
                },
            }
        }
    });
    ProxyHandle {
        rt: Some(rt),
        quiet,
        stop: Some(stop),
        stopped,
    }
}

/// Rule 7: wait while descriptors are short, never refuse; an `accept` error (EMFILE included)
/// pauses and the loop goes on.
async fn next_conn(listener: &TcpListener, rec: &Recorder) -> Option<TcpStream> {
    while !fds::may_accept() {
        if let Some((limit, open)) = fds::take_note() {
            rec.event(json!({"ev": "note", "what": "fd_limit", "limit": limit, "open": open}));
        }
        tokio::time::sleep(PAUSE).await;
    }
    match listener.accept().await {
        Ok((client, _)) => {
            let _ = client.set_nodelay(true);
            Some(client)
        }
        Err(_) => {
            tokio::time::sleep(PAUSE).await;
            None
        }
    }
}

/// One accepted connection that has no `conn` stream yet. `fds::may_accept` counts open `conn`
/// streams; this counts the connection from its accept until its `conn` opens or it ends, so
/// one waiting on its head, its upstream or its first bytes holds its two descriptors too.
struct Admitted;

impl Admitted {
    fn new() -> Admitted {
        fds::conn_opened();
        Admitted
    }
}

impl Drop for Admitted {
    fn drop(&mut self) {
        fds::conn_closed();
    }
}

/// What the `GOALCUP_TEST_*` variables set; all defaults without `test-hooks`.
struct Hooks {
    /// `GOALCUP_TEST_UPSTREAM`: a host sent to a local address.
    upstream: HashMap<String, SocketAddr>,
    /// `GOALCUP_TEST_EXTRA_ROOTS`: roots the upstream leg also trusts.
    roots: Vec<CertificateDer<'static>>,
    /// `GOALCUP_TEST_HANDSHAKE_MS`, else [`tls::HANDSHAKE_DEADLINE`].
    handshake: Duration,
}

#[cfg(feature = "test-hooks")]
fn test_hooks() -> Hooks {
    let pairs = std::env::var("GOALCUP_TEST_UPSTREAM").unwrap_or_default();
    let upstream = (pairs.split(|c: char| c == ',' || c.is_whitespace()))
        .filter_map(|p| p.split_once('='))
        .filter_map(|(name, addr)| Some((name.to_ascii_lowercase(), addr.parse().ok()?)))
        .collect();
    let roots = std::env::var_os("GOALCUP_TEST_EXTRA_ROOTS").and_then(|p| std::fs::read(p).ok());
    let roots = ca::certificates(&roots.unwrap_or_default());
    let roots = roots.into_iter().map(CertificateDer::from).collect();
    let ms = std::env::var("GOALCUP_TEST_HANDSHAKE_MS").ok();
    let handshake =
        (ms.and_then(|ms| ms.parse().ok())).map_or(tls::HANDSHAKE_DEADLINE, Duration::from_millis);
    Hooks {
        upstream,
        roots,
        handshake,
    }
}

#[cfg(not(feature = "test-hooks"))]
fn test_hooks() -> Hooks {
    Hooks {
        upstream: HashMap::new(),
        roots: Vec::new(),
        handshake: tls::HANDSHAKE_DEADLINE,
    }
}

/// The variables that would send goalcup's own traffic through a participant's proxy.
const PROXY_VARS: [&str; 4] = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"];

/// `goalcup setup` and `goalcup start` refuse a proxy network: goalcup does not chain through a
/// participant's proxy (owner, Nov 2026). The text names the variable, never its value, which can
/// hold a password. Inside a harness goalcup launched, `HTTPS_PROXY` is goalcup's own recorder.
/// `goalcup continue` does not check: refusing mid-run would only cost the participant time.
pub fn proxy_network(vars: &std::collections::BTreeMap<String, String>) -> Option<String> {
    if vars
        .get(crate::cli::time_left::FILE_ENV)
        .is_some_and(|v| !v.is_empty())
    {
        return None;
    }
    let var = PROXY_VARS
        .iter()
        .find(|k| vars.get(**k).is_some_and(|v| !v.trim().is_empty()))?;
    Some(format!(
        "Your network sends traffic through a proxy ({var} is set). goalcup does not support \
         proxy networks yet. Unset it or use another network, then run this again."
    ))
}

/// How long the TLS-inspection probe may take, name lookup included. Past it the network is not
/// judged: setup and start wait no longer than this.
const PROBE_DEADLINE: Duration = Duration::from_secs(5);

/// `goalcup setup` and `goalcup start` refuse a network that inspects TLS (owner, 29 Nov 2026):
/// the recording proxy trusts none of its certificates, so every model call would pass
/// unrecorded. One handshake to the first host of `connectors/model-hosts.toml` (no connector
/// lists its own), port 443, with the upstream roots; a certificate for it that they do not trust
/// refuses. Any other end (no name, refused, timeout, offline, a captive portal's own certificate)
/// is `None`: other checks own those. A test build probes only where `GOALCUP_TEST_UPSTREAM` says.
/// `goalcup continue` does not check, for [`proxy_network`]'s reason.
pub fn inspected_network() -> Option<String> {
    let list = toml::from_str::<toml::Table>(crate::connector::builtin::HOSTS).ok()?;
    let host = list.get("provider")?.get(0)?.as_str()?.to_owned();
    let hooks = test_hooks();
    let to = hooks.upstream.get(&host).copied();
    if cfg!(feature = "test-hooks") && to.is_none() {
        return None;
    }
    let name = ServerName::try_from(host.clone()).ok()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let sock = match to {
            Some(addr) => std::net::TcpStream::connect(addr),
            None => std::net::TcpStream::connect((host.as_str(), 443)),
        };
        let untrusted = sock.is_ok_and(|mut s| {
            let _ = s.set_read_timeout(Some(PROBE_DEADLINE));
            tls::untrusted(&mut s, name, hooks.roots)
        });
        let _ = tx.send(untrusted);
    });
    rx.recv_timeout(PROBE_DEADLINE).ok()?.then(|| {
        "Something on this computer or network inspects encrypted traffic, such as company \
         security software or an antivirus that scans HTTPS. goalcup cannot record your agent's \
         calls through it. Turn that scanning off, or use another computer or network, then run \
         this again."
            .to_owned()
    })
}

fn listed(d: Decision) -> Option<(Source, Kind)> {
    match d {
        Decision::Listed { source, kind, .. } => Some((source, kind)),
        _ => None,
    }
}

/// A request line's start: an upper-case method and a space.
fn looks_like_request(bytes: &[u8]) -> bool {
    let method = bytes.iter().take_while(|b| b.is_ascii_uppercase()).count();
    (3..=16).contains(&method) && bytes.get(method) == Some(&b' ')
}

/// One harness connection, section 1 from the head to the close.
async fn connection(b: Arc<Boot>, mut client: TcpStream, hold: Admitted) {
    let rec = &b.rec;
    let head = match connect::read_head(&mut client, rec).await {
        Ok(head) => head,
        Err(NoHead::Refused(r)) => {
            b.notes.note(rec, r.host.as_deref(), r.status);
            let _ = connect::answer(&mut client, r.status).await;
            return;
        }
        Err(NoHead::Closed) => return,
    };
    let (host, port) = (head.host.as_str(), head.port);
    let target = b.upstream.get(host).copied();
    let connect_listed = listed(b.hosts.decide(None, host).1);
    let tc = |reason, listed, fingerprint, client_prefix, upstream_prefix| TunnelConn {
        host: host.to_owned(),
        port,
        reason,
        listed,
        fingerprint,
        client_prefix,
        upstream_prefix,
        expected: b.hosts.is_expected(host),
        io: None,
    };
    let is_listed = connect_listed.is_some();
    let Ok(mut up) = connect::connect_upstream(rec, host, port, is_listed, target).await else {
        b.notes.note(rec, Some(host), 502);
        let _ = connect::answer(&mut client, 502).await;
        return;
    };
    if connect::answer(&mut client, 200).await.is_err() {
        return;
    }
    // A client that closes before sending a byte (a call cancelled while connecting) keeps its
    // listed meta; `name_loss` names no GAP while no byte moved.
    let first = match head.rest.is_empty() {
        false => head.rest.clone(),
        true => match connect::first_bytes(&mut client, &mut up).await {
            First::Client(bytes) => bytes,
            First::Server(bytes) => {
                let c = tc("not_tls", connect_listed, None, Bytes::new(), bytes);
                return run_tunnel(&b, hold, c, client, up).await;
            }
            First::ClientClosed | First::ServerClosed => {
                let c = tc("not_tls", connect_listed, None, Bytes::new(), Bytes::new());
                return run_tunnel(&b, hold, c, client, up).await;
            }
        },
    };
    let hello = match connect::peek_client_hello(&mut client, first).await {
        Hello::Parsed(hello) => hello,
        Hello::TooBig(bytes) => {
            let c = tc("hello_too_big", connect_listed, None, bytes, Bytes::new());
            return run_tunnel(&b, hold, c, client, up).await;
        }
        Hello::NotTls(bytes) if is_listed && looks_like_request(&bytes) => {
            // Plain HTTP to a listed host: decrypted with no TLS; the wire is the plaintext.
            let c = tc("", connect_listed, None, Bytes::new(), Bytes::new());
            let meta = ConnMeta {
                mode: "decrypt",
                reason: None,
                ..c.meta()
            };
            let (conn, p) = decrypt(&b, hold, meta, (client, up), bytes, false).await;
            return finish(rec, conn, p, |c| c, |plain| plain);
        }
        Hello::NotTls(bytes) | Hello::Closed(bytes) => {
            let c = tc("not_tls", connect_listed, None, bytes, Bytes::new());
            return run_tunnel(&b, hold, c, client, up).await;
        }
    };
    let (name, decision) = b.hosts.decide(hello.sni.as_deref(), host);
    let name = name.to_owned();
    let fp = hello.fingerprint;
    let fp16 = Some(fingerprint_hex16(&fp));
    let offer = tls::upstream_offer(&hello.alpn);
    let reason = match decision {
        Decision::Never => Some("sign_in"),
        Decision::NotListed => Some("not_listed"),
        Decision::Listed { pinned: true, .. } => Some("pinned"),
        _ if b.hosts.refused(rec.now(), &name, &fp) => Some("tls_refused"),
        _ if offer == Offer::Other => Some("alpn_other"),
        _ => None,
    };
    let dl = listed(decision);
    if let Some(reason) = reason {
        let c = tc(reason, dl, fp16, hello.bytes, Bytes::new());
        return run_tunnel(&b, hold, c, client, up).await;
    }
    // Upstream first, checked against the deciding name (C10). Any failure: a fresh TCP leg and a
    // tunnel, so the harness meets the real server itself. A failure with no TLS answer (a reset,
    // an EOF) is tried once more on a fresh leg first, both tries within the one deadline.
    let fresh = (target, is_listed);
    let connector = b.tls.client(offer).map(tokio_rustls::TlsConnector::from);
    let (Some(c), Ok(server_name)) = (connector, ServerName::try_from(name.clone())) else {
        let c = tc("upstream_untrusted", dl, fp16, hello.bytes, Bytes::new());
        return fresh_tunnel(&b, hold, c, client, fresh).await;
    };
    let end = tokio::time::Instant::now() + b.handshake;
    let timed_out = |_| Err(io::ErrorKind::TimedOut.into());
    let shake = |up| tokio::time::timeout_at(end, c.connect(server_name.clone(), up));
    let mut upstream_tls = shake(up).await.unwrap_or_else(timed_out);
    let failed = |r: &io::Result<_>| {
        let fail = r.as_ref().err().map(tls::classify_upstream_handshake);
        matches!(fail, Some(UpstreamFail::Failed(_)))
    };
    if failed(&upstream_tls) {
        let again = connect::connect_upstream(rec, host, port, is_listed, target);
        upstream_tls = match tokio::time::timeout_at(end, again).await {
            Ok(Ok(up)) => shake(up).await.unwrap_or_else(timed_out),
            Ok(Err(e)) => Err(e),
            Err(e) => timed_out(e),
        };
    }
    // An `h2`-only client whose upstream picked no ALPN is `alpn_other`: the legs would differ.
    let up_tls = match upstream_tls {
        Ok(t) if offer != Offer::H2 || t.get_ref().1.alpn_protocol().is_some() => t,
        other => {
            let fail = other.err().map(|e| tls::classify_upstream_handshake(&e));
            let (reason, io) = match fail {
                Some(UpstreamFail::Untrusted) => ("upstream_untrusted", None),
                Some(UpstreamFail::Failed(kind)) => ("upstream_handshake_failed", Some(kind)),
                _ => ("alpn_other", None),
            };
            let mut c = tc(reason, dl, fp16, hello.bytes, Bytes::new());
            c.io = io.map(|k| format!("{k:?}"));
            return fresh_tunnel(&b, hold, c, client, fresh).await;
        }
    };
    let chosen = up_tls.get_ref().1.alpn_protocol().map(<[u8]>::to_vec);
    let server = match hello.sni {
        Some(_) => Ok(b.tls.server(chosen.as_deref())),
        None => b.tls.server_for(chosen.as_deref(), host),
    };
    let Ok(server) = server else {
        // No SNI and no leaf can be made for the CONNECT host: the harness meets the real server
        // itself. The upstream certificate did verify; `upstream_untrusted` is the closest
        // PRD-01 reason for a leaf we cannot stand behind, chosen on purpose.
        drop(up_tls);
        let c = tc("upstream_untrusted", dl, fp16, hello.bytes, Bytes::new());
        return fresh_tunnel(&b, hold, c, client, fresh).await;
    };
    // Harness-leg TCP bytes; the ClientHello was read before the counter, so it is added.
    let wire = Arc::new([AtomicU64::new(0), AtomicU64::new(0)]);
    let hello_len = hello.bytes.len() as u64;
    let wire_now = || (hello_len + wire[0].load(Relaxed), wire[1].load(Relaxed));
    let counted = Counted {
        inner: client,
        n: wire.clone(),
    };
    let acceptor = tokio_rustls::TlsAcceptor::from(server);
    let accept = acceptor.accept(PrefixedIo::new(hello.bytes, counted));
    let client_tls = match tokio::time::timeout(b.handshake, accept).await {
        Ok(Ok(t)) => t,
        stalled_or_refused => {
            // Opened only now, so its meta tells the outcome. An alert teaches; a close after our
            // flight went out counts toward `SILENT_STRIKES`; a stall past the deadline teaches
            // nothing.
            let refusal = match stalled_or_refused {
                Ok(Err(e)) => Some(tls::classify_client_handshake(&e)),
                _ => None,
            };
            let alert = match refusal {
                Some(Refusal::Alert(alert)) => {
                    b.hosts.learn(rec, rec.now(), &name, &fp);
                    json!(alert)
                }
                Some(Refusal::NoAlert) => {
                    if wire[1].load(Relaxed) > 0 {
                        b.hosts.learn_silent(rec, rec.now(), &name, &fp);
                    }
                    json!(false)
                }
                None => json!(false),
            };
            let c = tc("tls_refused", dl, fp16, Bytes::new(), Bytes::new());
            drop(hold);
            return lost_tunnel(rec, &c, wire_now(), Some(json!({ "alert": alert })));
        }
    };
    b.hosts.trust(&name, &fp);
    let c = tc("", dl, fp16, Bytes::new(), Bytes::new());
    let meta = ConnMeta {
        mode: "decrypt",
        reason: None,
        alpn: chosen.as_deref().and_then(|a| std::str::from_utf8(a).ok()),
        tls: match client_tls.get_ref().1.protocol_version() {
            Some(rustls::ProtocolVersion::TLSv1_3) => Some("1.3"),
            Some(rustls::ProtocolVersion::TLSv1_2) => Some("1.2"),
            _ => None,
        },
        ..c.meta()
    };
    let h2 = chosen.as_deref() == Some(b"h2");
    let legs = (client_tls, up_tls);
    let (conn, p) = decrypt(&b, hold, meta, legs, Bytes::new(), h2).await;
    finish(
        rec,
        conn,
        p,
        |t| t.into_inner().0.into_inner().inner,
        |_| wire_now(),
    );
}

/// A tunnel; `hold` ends as its `conn` opens, at the start of `tunnel::run`.
async fn run_tunnel(b: &Boot, hold: Admitted, c: TunnelConn, client: TcpStream, up: TcpStream) {
    drop(hold);
    tunnel::run(&b.rec, &b.flags, &b.quiet, c, client, up).await
}

/// Opens the decrypted `conn` and relays it through its parser.
async fn decrypt<C, U>(
    b: &Boot,
    hold: Admitted,
    meta: ConnMeta<'_>,
    legs: (C, U),
    to_up: Bytes,
    h2: bool,
) -> (StreamHandle, Pumped<C, U>)
where
    C: AsyncRead + AsyncWrite + Unpin + Send,
    U: AsyncRead + AsyncWrite + Unpin + Send,
{
    let meta = serde_json::to_value(meta).unwrap_or_default();
    let (rec, prefixes) = (&b.rec, (to_up, Bytes::new()));
    drop(hold);
    let mut conn = rec.open(StreamKind::Conn, 0, 0, 0, OpenFlags::DECRYPTED, meta);
    let parser: Option<Box<dyn Parser>> = match (b.null, h2) {
        (true, _) => None,
        (false, true) => Some(Box::new(h2::H2::new(rec, conn.sid()))),
        (false, false) => Some(Box::new(http1::Http1::new(rec, conn.sid()))),
    };
    let p = pump::relay(rec, &mut conn, legs, prefixes, parser, &b.quiet, None).await;
    (conn, p)
}

/// Ends a decrypted `conn`. Rule 8: after an upstream failure the harness leg is reset;
/// otherwise both legs are dropped, the harness leg never shut down (`Pumped::client`). The END
/// tail's `up` and `down` are the harness leg's TCP bytes: `wire` gets the plaintext plus what
/// was read but not written, and gives the counts once the legs are gone.
fn finish<C, U>(
    rec: &Recorder,
    conn: StreamHandle,
    p: Pumped<C, U>,
    tcp: impl FnOnce(C) -> TcpStream,
    wire: impl FnOnce((u64, u64)) -> (u64, u64),
) {
    let (reason, plain_up, plain_down) = (p.reason, p.plain_up, p.plain_down);
    let read = (plain_up + p.unwritten[0], plain_down + p.unwritten[1]);
    if p.upstream_failed {
        connect::reset(tcp(p.client));
    } else {
        drop(p);
    }
    let (up, down) = wire(read);
    let tail = json!({"up": up, "down": down, "plain_up": plain_up, "plain_down": plain_down});
    conn.end(rec.now(), reason, Some(tail));
}

/// The upstream handshake failed: a fresh TCP connection (retried for a listed CONNECT target,
/// as the first) and a tunnel. If that connect fails too, the harness leg is reset and the conn
/// recorded as the tunnel with its loss.
async fn fresh_tunnel(
    b: &Boot,
    hold: Admitted,
    c: TunnelConn,
    client: TcpStream,
    (target, retry): (Option<SocketAddr>, bool),
) {
    match connect::connect_upstream(&b.rec, &c.host, c.port, retry, target).await {
        Ok(up) => run_tunnel(b, hold, c, client, up).await,
        Err(_) => {
            connect::reset(client);
            drop(hold);
            lost_tunnel(&b.rec, &c, (c.client_prefix.len() as u64, 0), None);
        }
    }
}

/// A tunnel `conn` whose bytes never passed: the GAP its reason names on a listed host, then END.
fn lost_tunnel(rec: &Recorder, c: &TunnelConn, (up, down): (u64, u64), tail: Option<Value>) {
    let meta = serde_json::to_value(c.meta()).unwrap_or_default();
    let at = rec.now();
    let mut conn = rec.open(StreamKind::Conn, 0, 0, 0, OpenFlags::TUNNEL, meta);
    c.name_loss(&mut conn, at, up + down, tail);
    conn.end(
        rec.now(),
        EndReason::Interrupted,
        Some(json!({"up": up, "down": down})),
    );
}

/// The harness leg's TCP bytes: read (`n[0]`) and written (`n[1]`).
struct Counted<T> {
    inner: T,
    n: Arc<[AtomicU64; 2]>,
}

impl<T: AsyncRead + Unpin> AsyncRead for Counted<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let r = Pin::new(&mut self.inner).poll_read(cx, buf);
        self.n[0].fetch_add((buf.filled().len() - before) as u64, Relaxed);
        r
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Counted<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(k)) = r {
            self.n[1].fetch_add(k as u64, Relaxed);
        }
        r
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
