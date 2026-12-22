//! `goalcup start` up to the hand-over (PRD-10 section 3): the facts the watchdog gets, a plan
//! refusal, the skill's place, the folder refusal, a denied approval and the deadline. Facts only.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use common::home::TempHome;
use common::worker::{FakeWorker, Inject, RUN_ID, Route};
use goalcup::cli::start::{Args, Ctx, prepare};
use goalcup::cli::{Server, isolated_home, setup_json, text};
use serde_json::{Value, json};

const TOKEN: &str = "ghp_START0123456789ABCDEFGH";

struct Fix {
    t: TempHome,
    project: PathBuf,
    connector: PathBuf,
}

impl Fix {
    /// A clean project folder holding the token in a covered `.env.local`, and a test connector
    /// whose skills folder is `skills`.
    fn new(skills: &str, extra: &str) -> Fix {
        Fix::with_program("true", skills, extra)
    }

    fn with_program(program: &str, skills: &str, extra: &str) -> Fix {
        let t = TempHome::new();
        let project = t.home().join("p");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join(".env.local"), format!("GH_TOKEN={TOKEN}\n")).unwrap();
        std::fs::write(project.join(".gitignore"), ".env.local\n").unwrap();
        let connector = t.home().join("tester.toml");
        let body = format!(
            "id = \"tester\"\nname = \"Tester\"\nprogram = \"{program}\"\nskills_dir = \"{skills}\"\n\
             first_screen = \"Press Enter.\"\n{extra}"
        );
        std::fs::write(&connector, body).unwrap();
        Fix {
            t,
            project,
            connector,
        }
    }

    /// Away from the project: the two never sit side by side.
    fn gc(&self) -> PathBuf {
        self.t.home().join("b/gc")
    }

    fn ctx(&self, server: Server) -> Ctx {
        let path = std::env::var("PATH").unwrap_or_default();
        Ctx {
            home: self.gc(),
            project: self.project.clone(),
            vars: [("PATH".to_owned(), path)].into(),
            server,
            // Nothing listens there: no test reaches the real GitHub.
            github_api: "http://127.0.0.1:9".to_owned(),
        }
    }

    fn args(&self) -> Args<'_> {
        Args {
            practice: true,
            connector: Some(&self.connector),
            ..Args::default()
        }
    }

    fn listing(&self, dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

#[test]
fn facts_hold_the_workspace_token_value_and_nothing_else_secret() {
    let fix = Fix::new("{home}/skills", "");
    let mut out = Vec::new();
    let ready = prepare(&fix.args(), &fix.ctx(Server::Off), &mut out)
        .unwrap_or_else(|s| panic!("{}", s.text));
    let facts = serde_json::to_value(&ready.facts).unwrap();
    let values = facts["values"].as_array().unwrap();
    assert!(!values.is_empty());
    let mut rest = facts.clone();
    rest.as_object_mut().unwrap().remove("values");
    assert!(!rest.to_string().contains(TOKEN));
    assert!(!String::from_utf8(out.clone()).unwrap().contains(TOKEN));
}

/// PRD-17 S7: the deadline comes from the server's `seconds_left` on the boot clock, so it sits
/// exactly that far after the wall clock read beside it, whatever the wall clock says.
#[test]
fn the_deadline_is_the_servers_seconds_left_from_now() {
    let fix = Fix::new("{home}/skills", "");
    let w = FakeWorker::start();
    let open = json!({"run_id": RUN_ID, "entry_id": "e0000000000000001", "segment": 0,
        "official_start": "2026-11-06T10:00:00Z", "deadline_at": "2026-11-06T12:00:00Z",
        "seconds_left": 7200});
    w.inject(
        Route::Open,
        Inject {
            answer: Some((201, open)),
            ..Inject::default()
        },
    );
    let ready = prepare(&fix.args(), &fix.ctx(Server::Url(w.url())), &mut Vec::new())
        .unwrap_or_else(|s| panic!("{}", s.text));
    let left = ready.facts.deadline.unwrap() - ready.facts.local_wall;
    assert!(left.abs_diff(7_200_000) < 1_000, "{left}");
}

#[test]
fn a_harness_that_is_not_installed_stops_the_start_before_anything_is_created() {
    let fix = Fix::with_program("goalcup-no-such-harness-xyz", "{home}/skills", "");
    let w = FakeWorker::start();
    let stop = prepare(&fix.args(), &fix.ctx(Server::Url(w.url())), &mut Vec::new())
        .err()
        .unwrap();
    assert_eq!(stop.code, 1);
    assert!(
        stop.text.contains("Tester is not installed"),
        "{}",
        stop.text
    );
    assert!(stop.text.contains("run the command again"), "{}", stop.text);
    assert!(!fix.gc().exists());
    assert_eq!(w.calls(), 0);
}

#[test]
fn a_plan_refusal_names_file_and_key_never_the_value_and_creates_no_run() {
    let extra = "[[refuse_if_set]]\nfile = \"{home}/settings.json\"\nkeys = [\"proxy\"]\n";
    let fix = Fix::new("{home}/skills", extra);
    let iso = isolated_home(&fix.gc(), "tester");
    std::fs::create_dir_all(&iso).unwrap();
    std::fs::write(
        iso.join("settings.json"),
        json!({"proxy": "SECRETVALUE-xyz"}).to_string(),
    )
    .unwrap();
    let stop = prepare(&fix.args(), &fix.ctx(Server::Off), &mut Vec::new())
        .err()
        .unwrap();
    assert_eq!(stop.code, 1);
    assert!(stop.text.contains("settings.json") && stop.text.contains("proxy"));
    assert!(!stop.text.contains("SECRETVALUE"));
    assert!(!fix.gc().join("runs").exists());
}

#[test]
fn the_skill_lands_in_the_harness_home_and_never_in_the_project() {
    let fix = Fix::new("{home}/skills", "");
    let before = fix.listing(&fix.project);
    let ready = prepare(&fix.args(), &fix.ctx(Server::Off), &mut Vec::new())
        .unwrap_or_else(|s| panic!("{}", s.text));
    let skill = ready.plan.home.join("skills/goal-cup/SKILL.md");
    assert!(skill.is_file());
    assert_eq!(fix.listing(&fix.project), before);
}

/// A tmux the harness starts runs its own server with the run's environment, never the
/// participant's or an earlier part's (G158): `TMUX` and `TMUX_PANE` are not handed on, and
/// `TMUX_TMPDIR` is a private folder named for this part, short enough that tmux's socket in it
/// fits macOS's 104-byte path for any uid and any `GOALCUP_HOME`.
#[test]
fn a_tmux_the_harness_starts_runs_its_own_server_in_a_folder_of_the_part() {
    use std::os::unix::fs::PermissionsExt;
    let fix = Fix::new("{home}/skills", "");
    let mut ctx = fix.ctx(Server::Off);
    for (k, v) in [
        ("TMUX", "/tmp/tmux-1000/default,4242,0"),
        ("TMUX_PANE", "%3"),
        ("TMUX_TMPDIR", "/tmp"),
    ] {
        ctx.vars.insert(k.into(), v.into());
    }
    let ready =
        prepare(&fix.args(), &ctx, &mut Vec::new()).unwrap_or_else(|s| panic!("{}", s.text));
    let v = &ready.plan.env;
    assert!(!v.contains_key("TMUX") && !v.contains_key("TMUX_PANE"));
    let dir = Path::new(&v["TMUX_TMPDIR"]);
    let named = format!("/tmp/goalcup-{}", ready.facts.entry);
    assert_eq!(dir, Path::new(&named), "outside GOALCUP_HOME, one per part");
    let m = std::fs::symlink_metadata(dir).unwrap();
    assert!(m.is_dir());
    assert_eq!(m.permissions().mode() & 0o777, 0o700);
    // macOS resolves `/tmp` to `/private/tmp`; uids go up to ten digits.
    let socket = format!("/private{}/tmux-4294967295/default", dir.display());
    assert!(socket.len() < 104, "{socket}");
    std::fs::remove_dir(dir).unwrap();
}

/// A tmux folder that is not safe to use (here a link someone put at its name) is never handed on:
/// `TMUX_TMPDIR` is unset, the participant's own too, and the start goes on.
#[test]
fn an_unsafe_tmux_folder_is_left_unset_and_the_start_goes_on() {
    let fix = Fix::new("{home}/skills", "");
    let w = FakeWorker::start();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let entry = format!("e{:08x}{:08x}", std::process::id(), nanos.subsec_nanos());
    let open = json!({"run_id": RUN_ID, "entry_id": entry, "segment": 0,
        "official_start": "2026-11-06T10:00:00Z", "deadline_at": "2026-11-06T12:00:00Z",
        "seconds_left": 7200});
    let answer = Some((201, open));
    w.inject(
        Route::Open,
        Inject {
            answer,
            ..Inject::default()
        },
    );
    let planted = PathBuf::from(format!("/tmp/goalcup-{entry}"));
    std::os::unix::fs::symlink(fix.t.home(), &planted).unwrap();
    let mut ctx = fix.ctx(Server::Url(w.url()));
    ctx.vars.insert("TMUX_TMPDIR".into(), "/tmp".into());
    let got = prepare(&fix.args(), &ctx, &mut Vec::new());
    std::fs::remove_file(&planted).unwrap();
    let ready = got.unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(ready.facts.entry, entry);
    assert!(!ready.plan.env.contains_key("TMUX_TMPDIR"));
}

#[test]
fn every_folder_problem_is_listed_at_once_and_nothing_is_created() {
    let fix = Fix::new("{home}/skills", "");
    std::fs::write(fix.project.join("notes.txt"), "x").unwrap();
    std::fs::write(fix.project.join(".env"), "A=1\n").unwrap();
    let stop = prepare(&fix.args(), &fix.ctx(Server::Off), &mut Vec::new())
        .err()
        .unwrap();
    assert!(stop.text.contains("notes.txt") && stop.text.contains(".env"));
    assert!(stop.text.ends_with(text::NOTHING_CREATED));
    assert!(!fix.gc().join("runs").exists());
}

#[test]
fn a_denied_approval_creates_no_run() {
    let fix = Fix::new("{home}/skills", "");
    let w = FakeWorker::start();
    w.inject(
        Route::DeviceToken,
        Inject {
            answer: Some((403, json!({"error": "denied"}))),
            ..Inject::default()
        },
    );
    let stop = prepare(&fix.args(), &fix.ctx(Server::Url(w.url())), &mut Vec::new())
        .err()
        .unwrap();
    assert_eq!(stop.code, 1);
    assert!(!fix.gc().join("runs").exists());
}

/// Runs the real `goalcup start --practice` in `fix`'s project folder, against `server`, and
/// kills it if it has not ended in two minutes.
fn spawn_start(fix: &Fix, server: &str) -> std::process::Output {
    spawn_start_to(fix, server, std::process::Stdio::piped())
}

/// `spawn_start` with the command's standard output set to `stdout`.
fn spawn_start_to(fix: &Fix, server: &str, stdout: std::process::Stdio) -> std::process::Output {
    use std::process::{Command, Stdio};
    let child = Command::new(env!("CARGO_BIN_EXE_goalcup"))
        .args(["start", "--practice", "--connector"])
        .arg(&fix.connector)
        .current_dir(&fix.project)
        .env("GOALCUP_SERVER", server)
        .env("GOALCUP_KEEP_PARTS", "1") // uploaded parts stay, for a test to read
        .env("GOALCUP_HOME", fix.gc())
        .env("HOME", fix.t.home())
        .env("XDG_CONFIG_HOME", fix.t.home())
        .envs(common::home::OFF_RUN.map(|k| (k, ""))) // empty: no proxy, not inside a run
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let id = child.id();
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let timer = std::thread::spawn(move || {
        // A message or a closed channel means the child ended (its pid may be reused); only a
        // timeout kills it.
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            wait.recv_timeout(std::time::Duration::from_secs(120))
        {
            let _ = Command::new("kill").arg("-9").arg(id.to_string()).status();
        }
    });
    let out = child.wait_with_output().unwrap();
    let _ = done.send(());
    let _ = timer.join();
    out
}

/// A terminal closed during the run: every write to standard output fails. The harness's exit code
/// is still the command's, and nothing panics.
#[cfg(target_os = "linux")]
#[test]
fn a_dead_stdout_does_not_panic_the_hand_over_and_the_exit_code_survives() {
    let fix = Fix::with_program("sh", "{home}/skills", "args = [\"-c\", \"exit 7\"]\n");
    let w = FakeWorker::start();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = spawn_start_to(&fix, &w.url(), writer.into());
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(7), "{err}");
    assert!(!err.contains("panicked"), "{err}");
}

/// PRD-10 section 3 steps 7 to 10: the hand-over. The harness runs, its exit code is the command's
/// exit code, the ready line is printed once, and the end screen follows from the sealed part.
#[cfg(target_os = "linux")]
#[test]
fn the_hand_over_passes_the_exit_code_and_ends_on_the_sealed_counts() {
    let fix = Fix::with_program("sh", "{home}/skills", "args = [\"-c\", \"exit 7\"]\n");
    let w = FakeWorker::start();
    let out = spawn_start(&fix, &w.url());
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(
        out.status.code(),
        Some(7),
        "{shown}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        shown.matches(&text::recording_now("Tester")).count(),
        1,
        "{shown}"
    );
    assert!(shown.contains(text::PART_RECORDED), "{shown}");
    let entry = fix.gc().join("runs").join(RUN_ID);
    let sealed = std::fs::read_dir(&entry)
        .unwrap()
        .filter_map(Result::ok)
        .any(|e| {
            std::fs::read_to_string(e.path().join("status.json"))
                .is_ok_and(|s| s.contains("\"sealed\""))
        });
    assert!(sealed);
}

/// A refused start leaves the project folder as it was and creates nothing under the home.
#[test]
fn a_refused_start_leaves_the_folder_and_the_home_untouched() {
    let fix = Fix::new("{home}/skills", "");
    std::fs::write(fix.project.join("notes.txt"), "x").unwrap();
    let before = fix.listing(&fix.project);
    let out = spawn_start(&fix, "off");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(fix.listing(&fix.project), before);
    assert!(!fix.gc().exists());
}

/// A harness that itself exits 78 is a recorded part, not a masking refusal: the exit code is the
/// harness's and the end screen is shown.
#[cfg(target_os = "linux")]
#[test]
fn a_harness_exit_of_78_is_not_a_masking_refusal() {
    let fix = Fix::with_program("sh", "{home}/skills", "args = [\"-c\", \"exit 78\"]\n");
    let w = FakeWorker::start();
    let out = spawn_start(&fix, &w.url());
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(78), "{shown}");
    assert!(shown.contains(text::PART_RECORDED), "{shown}");
}

/// Every `goalcup.log` under `dir`, joined.
fn logs(dir: &std::path::Path) -> String {
    let mut all = String::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            all += &logs(&p);
        } else if p.file_name().is_some_and(|n| n == "goalcup.log") {
            all += &std::fs::read_to_string(&p).unwrap_or_default();
        }
    }
    all
}

/// A fix whose harness is an executable script with `body`.
fn scripted(body: &str, extra: &str) -> Fix {
    use std::os::unix::fs::PermissionsExt;
    let fix = Fix::new("{home}/skills", extra);
    let script = fix.t.home().join("tester-bin");
    std::fs::write(&script, body).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let toml = std::fs::read_to_string(&fix.connector).unwrap();
    let program = format!("program = \"{}\"", script.display());
    std::fs::write(&fix.connector, toml.replace("program = \"true\"", &program)).unwrap();
    fix
}

/// An unreadable harness version is said on the start screen and the run still starts; a read
/// version says nothing of the kind, and neither says a version note.
#[test]
fn an_unread_harness_version_is_said_and_the_run_starts() {
    let note = "[[versions]]\nmatch = \"1.2.3\"\nsay = \"Tester 1.2.3 loses calls.\"\n";
    let screen = |fix: &Fix| {
        let w = FakeWorker::start();
        let mut out = Vec::new();
        prepare(&fix.args(), &fix.ctx(Server::Url(w.url())), &mut out)
            .unwrap_or_else(|s| panic!("{}", s.text));
        String::from_utf8(out).unwrap()
    };
    let rules = Some("the newest version of Tester it knows");
    let line = text::version_unread("Tester", true, rules);
    let unread = scripted("#!/bin/sh\nexit 1\n", note);
    let shown = screen(&unread);
    assert!(shown.contains(&line) && !shown.contains("loses calls"));
    // Said once: the recorded note is that line, not a second one (Linux's sleep-lock line says
    // "could not" too, so count the version line itself).
    assert_eq!(
        shown.matches("version could not be read").count(),
        1,
        "{shown}"
    );
    // On record in goalcup.log too, for when the harness clears the terminal.
    assert!(logs(unread.t.home()).contains("version_unread"));
    let read = scripted("#!/bin/sh\necho tester 1.2.3\n", "");
    assert!(!screen(&read).contains(&line));
    assert!(!logs(read.t.home()).contains("version_unread"));
}

/// Runs a real start whose harness script is `body`, with a note for 1.2.3. Returns the start
/// screen, the number of `version_note` events in the record, the `start` event and the text of
/// the run's `server.json`.
fn start_with_note(body: &str) -> (String, usize, Value, String) {
    let note = "[[versions]]\nmatch = \"1.2.3\"\nsay = \"Tester 1.2.3 loses calls.\"\n";
    let fix = scripted(&format!("#!/bin/sh\n{body}\n"), note);
    let w = FakeWorker::start();
    let out = spawn_start(&fix, &w.url());
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{shown}");
    let entries = std::fs::read_dir(fix.gc().join("runs").join(RUN_ID)).unwrap();
    let events: Vec<Value> = entries
        .flatten()
        .filter(|e| e.path().join("rec").is_dir())
        .flat_map(|e| common::recorder::records(&e.path()))
        .filter_map(|r| match r {
            goalcup_format::Record::Event { json, .. } => {
                serde_json::from_slice::<Value>(&json).ok()
            }
            _ => None,
        })
        .collect();
    let notes = events
        .iter()
        .filter(|ev| ev["ev"] == "note" && ev["what"] == "version_note");
    let start = events.iter().find(|ev| ev["ev"] == "start").cloned();
    let server = fix.gc().join("runs").join(RUN_ID).join("server.json");
    let server = std::fs::read_to_string(server).unwrap_or_default();
    (shown, notes.count(), start.unwrap_or_default(), server)
}

/// Point 4 (X3-2): a version line shaped like a key is masked where it is read, so neither the
/// start event nor `server.json` (what the run-open body sent) holds the key.
#[test]
fn a_version_line_shaped_like_a_key_is_masked() {
    let key = ["sk-", "proj-", &"a1B2".repeat(6)].concat();
    let (_, _, start, server) = start_with_note(&format!("echo using {key}"));
    assert_eq!(
        start["harness_version"],
        format!("using {}", "*".repeat(key.len()))
    );
    assert!(server.contains("harness_version"), "{server}");
    assert!(!server.contains(&key), "{server}");
}

/// A version with a note is told to the participant and recorded as a note event, and the run
/// still opens.
#[test]
fn a_version_note_is_said_and_recorded_and_the_run_still_opens() {
    let (shown, recorded, _, _) = start_with_note("echo tester v1.2.3");
    assert!(shown.contains("Tester 1.2.3 loses calls."), "{shown}");
    assert!(shown.contains(text::PART_RECORDED), "{shown}");
    assert_eq!(recorded, 1);
}

/// Another version says and records nothing; "1.2.30" is not "1.2.3".
#[test]
fn another_version_gets_no_note() {
    for version in ["1.2.4", "1.2.30"] {
        let (shown, recorded, _, _) = start_with_note(&format!("echo tester v{version}"));
        assert!(!shown.contains("loses calls"), "{shown}");
        assert_eq!(recorded, 0);
    }
}

/// The start event names the parsed build and the `[[versions]]` row that set the rules; null
/// for the base rules and for a version that could not be read.
#[test]
fn the_start_event_names_the_build_and_the_row() {
    // The last case prints nothing and exits 1 for `--version`, and runs as a clean harness.
    for (body, semver, row) in [
        ("echo tester v1.2.3", json!("1.2.3"), json!("1.2.3")),
        ("echo tester v1.2.4", json!("1.2.4"), Value::Null),
        ("[ \"$1\" != --version ]", Value::Null, Value::Null),
    ] {
        let (_, _, start, _) = start_with_note(body);
        assert_eq!(
            (&start["harness_semver"], &start["version_row"]),
            (&semver, &row),
            "{start}"
        );
    }
}

/// `goalcup start` on a proxy network stops at once with one plain line, before anything is
/// created; inside a harness goalcup launched (`GOALCUP_TIME_LEFT_FILE`) `HTTPS_PROXY` is
/// goalcup's own recorder, so that is no refusal.
#[test]
fn a_proxy_network_is_refused_before_anything_starts() {
    use std::process::Command;
    let fix = Fix::new("{home}/skills", "");
    let start = |envs: &[(&str, &str)]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_goalcup"));
        cmd.args(["start", "--practice", "--connector"])
            .arg(&fix.connector)
            .current_dir(&fix.project)
            .env("GOALCUP_SERVER", "off")
            .env("GOALCUP_HOME", fix.gc())
            .env("HOME", fix.t.home());
        for var in common::home::OFF_RUN {
            cmd.env_remove(var);
        }
        let out = cmd.envs(envs.iter().copied()).output().unwrap();
        let all = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.code(), all)
    };
    let (code, all) = start(&[("https_proxy", "http://u:s3cret@p:3128")]);
    assert_eq!(code, Some(1), "{all}");
    assert!(
        all.contains("(https_proxy is set). goalcup does not support proxy networks yet."),
        "{all}"
    );
    assert!(!all.contains("s3cret") && !fix.gc().exists(), "{all}");
    let (_, inside) = start(&[
        ("HTTPS_PROXY", "http://127.0.0.1:1"),
        ("GOALCUP_TIME_LEFT_FILE", "/x"),
    ]);
    assert!(!inside.contains("proxy networks"), "{inside}");
}

/// G141: on a network that inspects TLS, `goalcup start` stops at once with one plain line,
/// before any server call and before anything is created.
#[test]
fn an_inspected_network_is_refused_before_any_server_call() {
    use common::upstream::{Script, Upstream};
    let fix = Fix::new("{home}/skills", "");
    let worker = FakeWorker::start();
    let host = "api.anthropic.com";
    let inspector = Upstream::start(Script::ok(b"").with_tls(&[host], &[common::pki::HTTP11]));
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_goalcup"));
    cmd.args(["start", "--practice", "--connector"])
        .arg(&fix.connector)
        .current_dir(&fix.project)
        .env("GOALCUP_SERVER", worker.url())
        .env("GOALCUP_HOME", fix.gc())
        .env("HOME", fix.t.home())
        .env(
            "GOALCUP_TEST_UPSTREAM",
            format!("{host}={}", inspector.addr()),
        );
    for var in common::home::OFF_RUN {
        cmd.env_remove(var);
    }
    let out = cmd.output().unwrap();
    let all =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(all.contains("inspects encrypted traffic"), "{all}");
    assert_eq!(worker.calls(), 0, "{all}");
    assert!(!fix.gc().exists(), "{all}");
}

/// G34: setup's yes adds the connector's no_prompts_args, for the harness it was given for only;
/// without that yes the start screen says approvals stay on. The start records which it was.
#[test]
fn the_setup_yes_adds_the_no_prompts_args_for_that_harness_only() {
    let extra = "args = [\"go\"]\nno_prompts_args = [\"--no-asking\", \"{workspace}\"]\n";
    let fix = Fix::new("{home}/skills", extra);
    let start = |setup: Option<Value>| -> (Vec<String>, String, Vec<Value>) {
        let file = setup_json(&fix.gc());
        match setup {
            Some(v) => {
                std::fs::create_dir_all(fix.gc()).unwrap();
                std::fs::write(&file, v.to_string()).unwrap();
            }
            None => {
                let _ = std::fs::remove_file(&file);
            }
        }
        let mut out = Vec::new();
        let ready = prepare(&fix.args(), &fix.ctx(Server::Off), &mut out)
            .unwrap_or_else(|s| panic!("{}", s.text));
        let notes = ready
            .facts
            .notes
            .iter()
            .filter(|n| n["what"] == "no_prompts_args")
            .cloned()
            .collect();
        (
            ready.plan.argv.clone(),
            String::from_utf8(out).unwrap(),
            notes,
        )
    };
    let note = |added: bool| vec![json!({"ev": "note", "what": "no_prompts_args", "added": added})];
    let ws = fix.project.to_string_lossy().into_owned();
    let left = text::no_prompts_left("Tester");
    for setup in [
        None,
        Some(json!({"v": 1, "harness": "tester"})),
        Some(json!({"v": 1, "harness": "other", "prompts_off": true})),
        Some(json!({"v": 1, "harness": "tester", "prompts_off": false})),
    ] {
        let (argv, screen, notes) = start(setup);
        assert_eq!(argv, ["go"]);
        assert!(screen.contains(&left), "{screen}");
        assert_eq!(notes, note(false));
    }
    let (argv, screen, notes) = start(Some(
        json!({"v": 1, "harness": "tester", "prompts_off": true}),
    ));
    assert_eq!(argv, ["go", "--no-asking", ws.as_str()]);
    assert!(!screen.contains(&left), "{screen}");
    assert_eq!(notes, note(true));
}

/// The start screen for connector `extra` after a `setup.json` with `setup` (None: no file).
fn screen_with(extra: &str, setup: Option<Value>) -> String {
    let fix = Fix::new("{home}/skills", extra);
    if let Some(v) = setup {
        std::fs::create_dir_all(fix.gc()).unwrap();
        std::fs::write(setup_json(&fix.gc()), v.to_string()).unwrap();
    }
    let mut out = Vec::new();
    prepare(&fix.args(), &fix.ctx(Server::Off), &mut out).unwrap_or_else(|s| panic!("{}", s.text));
    String::from_utf8(out).unwrap()
}

const ROWS: &str =
    "no_prompts = [{ file = \"{home}/s.json\", key = \"permission\", value = \"allow\" }]\n";

/// A connector whose approvals are switched off by settings rows only: the last setup was for
/// this harness and did not say yes, and wrote and removed no row, so the start says goalcup
/// leaves the settings as they are, never that the harness asks.
#[test]
fn start_says_when_this_harness_settings_were_left() {
    for no in [
        json!({"v": 1, "harness": "tester"}),
        json!({"v": 1, "harness": "tester", "prompts_off": false}),
    ] {
        let screen = screen_with(ROWS, Some(no));
        let left = text::no_prompts_left("Tester");
        assert!(screen.contains(&left), "{screen}");
        assert!(!left.contains("will stop"), "{left}");
    }
}

/// `setup.json` holds the last setup only: one for another harness, or none, says nothing about
/// this harness's rows, so a settings-rows-only connector gets no line.
#[test]
fn start_says_nothing_when_setup_names_another_harness_or_none() {
    let other = json!({"v": 1, "harness": "other", "prompts_off": true});
    for setup in [Some(other), None] {
        let screen = screen_with(ROWS, setup);
        assert!(
            !screen.contains(&text::no_prompts_left("Tester")),
            "{screen}"
        );
    }
}

#[test]
fn start_says_nothing_when_setup_switched_prompts_off() {
    let yes = json!({"v": 1, "harness": "tester", "prompts_off": true});
    let screen = screen_with(ROWS, Some(yes));
    assert!(
        !screen.contains(&text::no_prompts_left("Tester")),
        "{screen}"
    );
}

#[test]
fn a_connector_with_nothing_to_switch_off_gets_no_line() {
    let screen = screen_with("", None);
    assert!(
        !screen.contains(&text::no_prompts_left("Tester")),
        "{screen}"
    );
}

/// A connector with settings rows only records no `no_prompts_args` note.
#[test]
fn settings_rows_only_leave_the_record_unchanged() {
    let fix = Fix::new("{home}/skills", ROWS);
    let ready = prepare(&fix.args(), &fix.ctx(Server::Off), &mut Vec::new())
        .unwrap_or_else(|s| panic!("{}", s.text));
    assert!(
        ready
            .facts
            .notes
            .iter()
            .all(|n| n["what"] != "no_prompts_args")
    );
}

#[test]
fn the_unreachable_line_has_one_prefix() {
    let fix = Fix::new("{home}/skills", "");
    let out = spawn_start(&fix, "http://127.0.0.1:9");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("could not reach its server"), "{err}");
    assert!(!err.contains("goalcup: goalcup"), "{err}");
}

/// `--name` is for a competition run's sign-up: the parser refuses it beside `--practice` or
/// `--test`.
#[test]
fn the_name_flag_is_refused_beside_practice_and_test() {
    let fix = Fix::new("{home}/skills", "");
    for kind in ["--practice", "--test"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_goalcup"))
            .args(["start", kind, "--name", "x"])
            .current_dir(&fix.project)
            .env("GOALCUP_SERVER", "off")
            .env("GOALCUP_HOME", fix.gc())
            .env("HOME", fix.t.home())
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{err}");
        assert!(
            err.contains("--name") && err.contains("cannot be used"),
            "{err}"
        );
        assert!(!fix.gc().exists(), "{err}");
    }
}

/// A competition start with `--name` prints the approval address with the name as its last
/// parameter; the body sent to `/v1/device` is the one sent without a name.
#[test]
fn a_competition_start_puts_the_name_on_the_approval_address_only() {
    use goalcup::cli::approve::{Ask, begin};
    use goalcup::cli::{ConnectorSource, RunMode};
    // GitHub refuses the connection, so the repository check lets the start go on.
    let (_held, closed) = common::ports::refusing();
    let api = format!("http://{closed}");
    let c = ConnectorSource {
        id: "tester".into(),
        name: "Tester".into(),
        source: "builtin".into(),
    };
    let start = |name: Option<&str>| {
        let (w, home, mut out) = (FakeWorker::start(), TempHome::new(), Vec::new());
        let ask = Ask {
            mode: RunMode::Competition,
            connector: &c,
            connector_sha256: &"0".repeat(64),
            workspace: Path::new("/work"),
            session_id: "s",
            harness_version: Some("1.2.3"),
            repo: Some("o/r"),
            github_api: &api,
            hosts_file: None,
            hosts: &Default::default(),
            machine: json!({"os": "linux"}),
            name,
        };
        begin(home.home(), &Server::Url(w.url()), &ask, &mut out)
            .unwrap_or_else(|s| panic!("{}", s.text));
        (String::from_utf8(out).unwrap(), w.device_bodies())
    };
    let (shown, named) = start(Some("Night Owl"));
    let address = "http://127.0.0.1/approve?code=BCDF-GHJK&name=Night%20Owl";
    assert!(shown.lines().any(|l| l.ends_with(address)), "{shown}");
    let (_, plain) = start(None);
    assert_eq!(named.len(), 1);
    assert_eq!(named, plain);
}

/// The same through `prepare`, the entry `goalcup start` uses: `--name`, trimmed, ends the
/// approval address it prints.
#[test]
fn prepare_with_a_name_prints_the_approval_address_with_the_name() {
    let fix = Fix::new("{home}/skills", "");
    let w = FakeWorker::start();
    let (api, _) = github(200, r#"{"private":false}"#);
    let mut ctx = fix.ctx(Server::Url(w.url()));
    ctx.github_api = api;
    let a = Args {
        name: Some(" Night Owl "),
        ..competition(&fix)
    };
    let mut out = Vec::new();
    prepare(&a, &ctx, &mut out).unwrap_or_else(|s| panic!("{}", s.text));
    let shown = String::from_utf8(out).unwrap();
    let address = "http://127.0.0.1/approve?code=BCDF-GHJK&name=Night%20Owl";
    assert!(shown.lines().any(|l| l.ends_with(address)), "{shown}");
}

/// `--name` carries no rule here: the website's form judges it. A blank name is no name; a very
/// long one and one with a control character go on the link, percent-encoded.
#[test]
fn prepare_puts_any_name_on_the_link_and_drops_a_blank_one() {
    let fix = Fix::new("{home}/skills", "");
    let (api, _) = github(200, r#"{"private":false}"#);
    let long = "é".repeat(200);
    let cases = [
        ("  ", String::new()),
        ("Night\u{7}Owl", "&name=Night%07Owl".to_owned()),
        (long.as_str(), format!("&name={}", "%C3%A9".repeat(200))),
    ];
    for (name, tail) in cases {
        let w = FakeWorker::start();
        let mut ctx = fix.ctx(Server::Url(w.url()));
        ctx.github_api = api.clone();
        let a = Args {
            name: Some(name),
            ..competition(&fix)
        };
        let mut out = Vec::new();
        prepare(&a, &ctx, &mut out).unwrap_or_else(|s| panic!("{}", s.text));
        let shown = String::from_utf8(out).unwrap();
        let address = format!("http://127.0.0.1/approve?code=BCDF-GHJK{tail}");
        assert!(shown.lines().any(|l| l.ends_with(&address)), "{shown}");
    }
}

/// GitHub's fake for the token check: every request gets `status` and `body`. Returns its address
/// and the head of each request it got.
fn github(status: u16, body: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let (listener, addr) = common::ports::held();
    let heads = Arc::new(Mutex::new(Vec::new()));
    let kept = heads.clone();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            kept.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buf[..n]).into_owned());
            let _ = write!(
                s,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (format!("http://{addr}"), heads)
}

fn competition(fix: &Fix) -> Args<'_> {
    Args {
        repo: Some("o/r"),
        connector: Some(&fix.connector),
        ..Args::default()
    }
}

/// A token GitHub does not accept (401: bad, expired or revoked) stops a competition start before
/// the approval is asked, with one line that never holds the token; the token went to GitHub as
/// the request's bearer, for the run's repository.
#[test]
fn a_token_github_does_not_accept_stops_the_start_before_the_approval() {
    let fix = Fix::new("{home}/skills", "");
    let w = FakeWorker::start();
    let (api, heads) = github(401, r#"{"message":"Bad credentials"}"#);
    let mut ctx = fix.ctx(Server::Url(w.url()));
    ctx.github_api = api;
    let mut out = Vec::new();
    let stop = prepare(&competition(&fix), &ctx, &mut out).err().unwrap();
    assert_eq!((stop.code, stop.text.as_str()), (1, text::TOKEN_REFUSED));
    assert_eq!(w.calls(), 0);
    assert!(!fix.gc().join("runs").exists());
    let shown = String::from_utf8(out).unwrap() + &stop.text + &logs(fix.t.home());
    assert!(!shown.contains(TOKEN), "{shown}");
    let heads = heads.lock().unwrap().clone();
    assert_eq!(heads.len(), 1, "{heads:?}");
    let head = heads[0].to_ascii_lowercase();
    assert!(head.starts_with("get /repos/o/r "), "{head}");
    let bearer = format!("authorization: bearer {}", TOKEN.to_ascii_lowercase());
    assert!(head.contains(&bearer), "{head}");
}

/// Point 3: a check that gets no usable answer never stops a start. Every answer but a 401, and
/// no answer at all (a refused port; a timeout is the same transport failure), lets it go on.
#[test]
fn a_token_check_without_a_refusal_lets_the_start_go_on() {
    use goalcup::cli::approve::check_token;
    for (status, body) in [
        (200, r#"{"permissions":{"push":false}}"#),
        (200, "not json"),
        (403, r#"{"message":"API rate limit exceeded"}"#),
        (404, r#"{"message":"Not Found"}"#),
        (500, ""),
        (502, "<html>bad gateway</html>"),
    ] {
        let (api, heads) = github(status, body);
        let got = check_token(&api, "o/r", TOKEN);
        assert!(got.is_ok(), "{status} {body}: {got:?}");
        assert_eq!(heads.lock().unwrap().len(), 1, "{status} {body}");
    }
    let (_held, closed) = common::ports::refusing();
    assert!(check_token(&format!("http://{closed}"), "o/r", TOKEN).is_ok());
}

/// A competition start whose token GitHub accepts, or whose check gets a 500, goes on to the
/// approval and the open run; the screen and the logs say nothing of the check and never hold
/// the token.
#[test]
fn an_accepted_or_unanswered_token_check_lets_the_competition_start_open_the_run() {
    for (status, body) in [(200, r#"{"private":false}"#), (500, "")] {
        let fix = Fix::new("{home}/skills", "");
        let w = FakeWorker::start();
        let (api, heads) = github(status, body);
        let mut ctx = fix.ctx(Server::Url(w.url()));
        ctx.github_api = api;
        let mut out = Vec::new();
        let ready =
            prepare(&competition(&fix), &ctx, &mut out).unwrap_or_else(|s| panic!("{}", s.text));
        assert_eq!(ready.facts.run, RUN_ID);
        let asked = heads.lock().unwrap().clone();
        assert!(
            asked[0]
                .to_ascii_lowercase()
                .contains("authorization: bearer")
        );
        let shown = String::from_utf8(out).unwrap() + &logs(fix.t.home());
        for said in [text::TOKEN_REFUSED, TOKEN, "HTTP 500", "unreadable"] {
            assert!(!shown.contains(said), "{status} {said}: {shown}");
        }
    }
}

/// With `GOALCUP_SERVER=off` the repository is not checked, and neither is the token: GitHub
/// gets no request.
#[test]
fn a_local_only_start_never_checks_the_token() {
    let fix = Fix::new("{home}/skills", "");
    let (api, heads) = github(401, "");
    let mut ctx = fix.ctx(Server::Off);
    ctx.github_api = api;
    prepare(&competition(&fix), &ctx, &mut Vec::new()).unwrap_or_else(|s| panic!("{}", s.text));
    assert!(heads.lock().unwrap().is_empty());
}

/// A practice run has no token of its own: GitHub is never asked.
#[test]
fn a_practice_run_never_checks_the_token() {
    let fix = Fix::new("{home}/skills", "");
    let w = FakeWorker::start();
    let (api, heads) = github(401, "");
    let mut ctx = fix.ctx(Server::Url(w.url()));
    ctx.github_api = api;
    prepare(&fix.args(), &ctx, &mut Vec::new()).unwrap_or_else(|s| panic!("{}", s.text));
    assert!(heads.lock().unwrap().is_empty());
}
