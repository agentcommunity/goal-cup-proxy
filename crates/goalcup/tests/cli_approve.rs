//! `goalcup start` steps 3 to 5 (PRD-10 section 3, PRD-17 SC2) against the fake Worker: the
//! approval line, a denial, an expired code, an absent server and Ctrl-C each end with one line
//! and create nothing; the credential is 0600 and nowhere else; a non-empty repository is refused
//! before any approval request. Facts and the contract words only.

mod common;

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use common::ports;
use common::worker::{CREDENTIAL, FakeWorker, Inject, Route};
use goalcup::cli::approve::{Ask, Stop, begin};
use goalcup::cli::{ConnectorSource, RunMode, Server};
use goalcup::pipeline::Mono;
use serde_json::{Value, json};

/// Ctrl-C is process-wide, so the cases run one at a time.
static ONE: Mutex<()> = Mutex::new(());

const SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn connector() -> ConnectorSource {
    ConnectorSource {
        id: "agent".into(),
        name: "Agent".into(),
        source: "builtin".into(),
    }
}

fn ask<'a>(c: &'a ConnectorSource, repo: Option<&'a str>, api: &'a str) -> Ask<'a> {
    ask_in(RunMode::Competition, c, repo, api)
}

fn ask_in<'a>(
    mode: RunMode,
    c: &'a ConnectorSource,
    repo: Option<&'a str>,
    api: &'a str,
) -> Ask<'a> {
    Ask {
        mode,
        connector: c,
        connector_sha256: SHA,
        workspace: Path::new("/work"),
        session_id: "s",
        harness_version: Some("1.2.3"),
        repo,
        github_api: api,
        hosts_file: None,
        hosts: Box::leak(Box::default()),
        machine: json!({"os": "Linux"}),
        name: None,
    }
}

/// Runs `begin` against `server`; the home must hold nothing if it stopped.
fn start(
    server: &Server,
    repo: Option<&str>,
    api: &str,
) -> (
    tempfile::TempDir,
    Result<goalcup::cli::approve::Opened, Stop>,
    String,
) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    start_held(server, repo, api)
}

/// `start` for a caller that already holds `ONE` (a process-wide signal must not reach another test).
fn start_held(
    server: &Server,
    repo: Option<&str>,
    api: &str,
) -> (
    tempfile::TempDir,
    Result<goalcup::cli::approve::Opened, Stop>,
    String,
) {
    let home = tempfile::tempdir().unwrap();
    let (c, mut out) = (connector(), Vec::new());
    let got = begin(home.path(), server, &ask(&c, repo, api), &mut out);
    (home, got, String::from_utf8(out).unwrap())
}

fn url(w: &FakeWorker) -> Server {
    Server::Url(w.url())
}

fn empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().next().is_none()
}

fn stops(w: &FakeWorker, route: Route, status: u16) -> Stop {
    w.inject(
        route,
        Inject {
            answer: Some((status, json!({"error": "x"}))),
            ..Inject::default()
        },
    );
    let (home, got, _) = start(&url(w), None, "");
    assert!(empty(home.path()), "a stopped start created something");
    got.unwrap_err()
}

#[test]
fn the_code_line_ends_with_the_contract_words_and_the_run_opens() {
    let w = FakeWorker::start();
    let (home, got, out) = start(&url(&w), None, "");
    let opened = got.unwrap();
    assert!(
        out.lines()
            .any(|l| l.ends_with("shows the code BCDF-GHJK.")),
        "{out}"
    );
    assert!(opened.run.starts_with('r') && opened.entry.starts_with('e'));
    // The deadline is the server's seconds_left on the boot clock (PRD-17 S7).
    let left = opened.deadline.unwrap().ns() - Mono::now().ns();
    assert!(
        (86_300 * 1_000_000_000..=86_400 * 1_000_000_000).contains(&left),
        "{left}"
    );
    assert!(
        home.path()
            .join("runs")
            .join(&opened.run)
            .join("server.json")
            .is_file()
    );
}

#[test]
fn the_credential_is_0600_and_nowhere_else() {
    let w = FakeWorker::start();
    let (home, got, out) = start(&url(&w), None, "");
    let opened = got.unwrap();
    let dir = home.path().join("runs").join(&opened.run);
    let file = dir.join("credential");
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), CREDENTIAL);
    assert_eq!(
        std::fs::metadata(dir.join("server.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let record = std::fs::read_to_string(dir.join("server.json")).unwrap();
    assert!(!record.contains(CREDENTIAL) && !out.contains(CREDENTIAL));
    assert!(!format!("{opened:?}").contains(CREDENTIAL));
    assert_eq!(
        serde_json::from_str::<Value>(&record).unwrap()["server"],
        w.url()
    );
}

#[test]
fn a_denial_an_expired_code_and_an_absent_server_create_nothing() {
    let w = FakeWorker::start();
    assert_eq!(stops(&w, Route::DeviceToken, 403).code, 1);
    assert_eq!(stops(&w, Route::DeviceToken, 410).code, 1);
    let (_held, addr) = ports::refusing();
    let (home, got, _) = start(&Server::Url(format!("http://{addr}")), None, "");
    assert_eq!(got.unwrap_err().code, 3);
    assert!(empty(home.path()));
}

#[test]
fn an_outage_or_429_after_approval_is_waited_out_and_the_run_opens() {
    let w = FakeWorker::start();
    for (status, retry_after) in [(502, None), (429, Some(1))] {
        w.inject(
            Route::Open,
            Inject {
                answer: Some((status, json!({"error": "upstream_error"}))),
                retry_after,
                ..Inject::default()
            },
        );
    }
    let (home, got, shown) = start(&url(&w), None, "");
    let opened = got.unwrap();
    // The first repeat says goalcup is still trying; later ones say nothing more.
    assert_eq!(
        shown.matches(goalcup::cli::text::STILL_TRYING).count(),
        1,
        "{shown}"
    );
    assert!(
        home.path()
            .join("runs")
            .join(&opened.run)
            .join("credential")
            .is_file()
    );
}

#[test]
fn ctrl_c_while_waiting_creates_nothing() {
    let w = FakeWorker::start();
    w.inject(
        Route::DeviceToken,
        Inject {
            answer: Some((202, json!({"status": "pending"}))),
            ..Inject::default()
        },
    );
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(300));
        // SAFETY: signals this test process, whose handler `begin` has installed.
        unsafe { libc::kill(libc::getpid(), libc::SIGINT) };
    });
    let (home, got, _) = start_held(&url(&w), None, "");
    assert_eq!(got.unwrap_err().code, 1);
    assert!(empty(home.path()));
}

#[test]
fn a_server_message_that_ends_in_a_full_stop_is_not_followed_by_a_second() {
    let w = FakeWorker::start();
    w.inject(
        Route::Open,
        Inject {
            answer: Some((
                403,
                json!({"error": "window_closed", "message": "after the start window you can only continue."}),
            )),
            ..Inject::default()
        },
    );
    let (_home, got, _) = start(&url(&w), None, "");
    let said = got.unwrap_err().text;
    assert!(said.contains("only continue"), "{said}");
    assert!(!said.contains(".."), "{said}");
}

#[test]
fn a_stop_after_the_open_points_to_continue_not_to_a_new_start() {
    let said = goalcup::cli::text::opened_then_stopped("r0123456789abcdef");
    assert!(
        said.contains("goalcup continue r0123456789abcdef"),
        "{said}"
    );
    assert!(!said.contains("start again"), "{said}");
}

#[test]
fn a_repository_with_commits_is_refused_before_any_approval() {
    // GitHub's fake has a first commit. The server is a closed port: if the approval were
    // asked first the stop would be exit 3.
    let api = github("[{}]");
    let (_held, closed) = ports::refusing();
    let (home, got, out) = start(&Server::Url(format!("http://{closed}")), Some("o/r"), &api);
    assert_eq!(got.unwrap_err().code, 1);
    assert!(out.is_empty() && empty(home.path()));
}

#[test]
fn a_local_only_run_asks_for_nothing() {
    let (home, got, out) = start(&Server::Off, Some("o/r"), "");
    let opened = got.unwrap();
    assert!(out.is_empty() && opened.deadline.is_none() && opened.token.is_none());
    let dir = home.path().join("runs").join(&opened.run);
    assert!(dir.join("server.json").is_file() && !dir.join("credential").exists());
}

/// GitHub's fake: public, and `commits` as the answer to the commits list.
fn github(commits: &'static str) -> String {
    let (listener, addr) = ports::held();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap_or(0);
            let body = if String::from_utf8_lossy(&buf[..n]).contains("/commits") {
                commits
            } else {
                r#"{"private":false}"#
            };
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    format!("http://{addr}")
}

/// Forwards to the fake Worker and keeps the body of `POST /v1/runs`.
fn spy(worker: &FakeWorker) -> (Server, std::sync::Arc<Mutex<Vec<Value>>>) {
    let (listener, addr) = ports::held();
    let (to, seen) = (
        worker.url().trim_start_matches("http://").to_owned(),
        std::sync::Arc::new(Mutex::new(Vec::new())),
    );
    let kept = seen.clone();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let (to, kept) = (to.clone(), kept.clone());
            std::thread::spawn(move || {
                let up = std::net::TcpStream::connect(to).unwrap();
                let (mut c, mut u) = (std::io::BufReader::new(client), std::io::BufReader::new(up));
                loop {
                    let Some((head, body)) = message(&mut c) else {
                        return;
                    };
                    if head.starts_with("POST /v1/runs ") {
                        kept.lock()
                            .unwrap()
                            .push(serde_json::from_slice(&body).unwrap());
                    }
                    u.get_mut()
                        .write_all(&[head.as_bytes(), &body].concat())
                        .unwrap();
                    let Some((head, body)) = message(&mut u) else {
                        return;
                    };
                    c.get_mut()
                        .write_all(&[head.as_bytes(), &body].concat())
                        .unwrap();
                }
            });
        }
    });
    (Server::Url(format!("http://{addr}")), seen)
}

/// One HTTP message: its head as read (with the blank line) and its body.
fn message<R: Read>(r: &mut std::io::BufReader<R>) -> Option<(String, Vec<u8>)> {
    use std::io::BufRead;
    let (mut head, mut len) = (String::new(), 0usize);
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse().ok()?;
        }
        head += &line;
        if line == "\r\n" {
            break;
        }
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    Some((head, body))
}

#[test]
fn the_open_call_names_the_repository_each_mode_needs() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let sent = |mode, repo: Option<&str>, api: &str| {
        let w = FakeWorker::start();
        let (server, seen) = spy(&w);
        let (home, c, mut out) = (tempfile::tempdir().unwrap(), connector(), Vec::new());
        begin(home.path(), &server, &ask_in(mode, &c, repo, api), &mut out).unwrap();
        let body = seen.lock().unwrap()[0].clone();
        body["repo_url"].clone()
    };
    // No GitHub call for practice: its API address is a refused port.
    let (_held, closed) = ports::refusing();
    let none = format!("http://{closed}");
    assert_eq!(
        sent(RunMode::Practice, None, &none),
        "https://github.com/agentcommunity/goalcup-matrix-empty"
    );
    assert_eq!(sent(RunMode::Test, None, &none), Value::Null);
    let api = github("[]");
    assert_eq!(
        sent(RunMode::Test, Some("o/r"), &api),
        "https://github.com/o/r"
    );
    assert_eq!(
        sent(RunMode::Competition, Some("o/r"), &api),
        "https://github.com/o/r"
    );
}

/// An unreadable harness version goes up as the string "unknown", never null; a read one as read.
#[test]
fn an_unread_harness_version_is_sent_as_unknown_and_the_run_opens() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let sent = |version: Option<&'static str>| {
        let w = FakeWorker::start();
        let (server, seen) = spy(&w);
        let (home, c, mut out) = (tempfile::tempdir().unwrap(), connector(), Vec::new());
        let (_held, closed) = ports::refusing();
        let api = format!("http://{closed}");
        let mut a = ask_in(RunMode::Practice, &c, None, &api);
        a.harness_version = version;
        begin(home.path(), &server, &a, &mut out).unwrap();
        let body = seen.lock().unwrap()[0].clone();
        body["harness_version"].clone()
    };
    assert_eq!(sent(None), json!("unknown"));
    assert_eq!(sent(Some("1.2.3")), json!("1.2.3"));
}

/// A long harness version is cut to 64 UTF-16 units (the Worker counts `.length`) at a char
/// boundary; a short one passes unchanged.
#[test]
fn a_long_harness_version_is_cut_to_64_units_on_the_wire() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let sent = |version: &'static str| {
        let w = FakeWorker::start();
        let (server, seen) = spy(&w);
        let (home, c, mut out) = (tempfile::tempdir().unwrap(), connector(), Vec::new());
        let (_held, closed) = ports::refusing();
        let api = format!("http://{closed}");
        let mut a = ask_in(RunMode::Practice, &c, None, &api);
        a.harness_version = Some(version);
        begin(home.path(), &server, &a, &mut out).unwrap();
        let body = seen.lock().unwrap()[0].clone();
        body["harness_version"].as_str().unwrap().to_owned()
    };
    let long = "v".repeat(200);
    assert_eq!(sent(Box::leak(long.into_boxed_str())), "v".repeat(64));
    // 63 ASCII then a 4-byte char (2 units): 65 units, so the char goes.
    let edge: &'static str = Box::leak(format!("{}\u{1F600}x", "a".repeat(63)).into_boxed_str());
    assert_eq!(sent(edge), "a".repeat(63));
    // 32 two-unit chars make exactly 64 units; the rest is cut.
    let wide: &'static str = Box::leak("\u{1F600}".repeat(40).into_boxed_str());
    let got = sent(wide);
    assert_eq!(got.encode_utf16().count(), 64);
    assert_eq!(sent("1.2.3"), "1.2.3");
}
