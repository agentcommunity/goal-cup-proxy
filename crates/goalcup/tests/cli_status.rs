//! `goalcup status` (PRD-10 section 4): the recording state from facts in the table's order, one
//! problem line per cause, the note lines, pid liveness, and `status --json` passing the three files
//! through. Facts and the contract word `PROBLEM:` only; every sentence is compared with `text.rs`.

mod cli_common;
mod common;

use std::process::{Command, Output};

use cli_common::{ENTRY, RUN, T0, live, part, put, server_json, status, with};
use common::home::TempHome;
use goalcup::cli::status::{State, State as S, block, decide, problems};
use goalcup::cli::{self, text};
use goalcup::pipeline::status::{Mode, Mode as M};
use serde_json::{Value, json};

/// Each row of the table from a fixture, in its order: a dead recorder with a live watchdog, both
/// dead with the harness alive (`recover`) or gone (`continue`), past the deadline (`seal`), null
/// mode with no retry count, losing. `PROBLEM:` starts exactly the rows whose line names a command,
/// that line names no other one, the two lines a full disk can show say to free space, and only a
/// part that records is called `recording` (point 6).
#[test]
fn state_rows_in_table_order() {
    let (e, null) = (json!({}), json!({"off": {"since": "2026-11-07T09:50:00Z"}}));
    let losing = json!({"losing": {"streams_in_gap": 2, "dropped_bytes": 12_000_000}});
    let slow = json!({"writer_idle_ms": 14_500});
    let cont = format!("goalcup continue {RUN}");
    // (mode, patch, alive: r recorder w watchdog h harness, age in s, state, the line's command)
    #[rustfmt::skip]
    let mut rows = vec![
        (M::Sealed, &e, "", 999, S::Sealed { at: T0 }, None),
        (M::Recording, &e, "h", 5, S::Recover { since: T0 }, Some("goalcup recover")),
        (M::Recording, &e, "", 60, S::Continue { since: T0 }, Some(cont.as_str())),
        (M::Recording, &e, "", 121, S::Stale { since: T0 }, Some(cont.as_str())),
        (M::Recording, &e, "", 86_400, S::Over { since: T0 }, Some("goalcup seal")),
        (M::Recording, &e, "h", 86_400, S::Over { since: T0 }, Some("goalcup seal")),
        (M::Null, &null, "rwh", 3, S::Null { since: T0 - 600 }, Some("")),
        (M::Recording, &e, "rwh", 11, S::NotAnswering { since: T0 }, None),
        (M::Losing, &losing, "rwh", 1, S::Losing { streams: 2, bytes: 12_000_000 }, None),
        (M::WriterSlow, &slow, "rwh", 1, S::WriterSlow { secs: 14 }, None),
        (M::Recording, &e, "rwh", 1, S::Recording, None),
    ];
    for mode in [M::Recording, M::Losing, M::Null] {
        rows.push((mode, &e, "wh", 5, S::Restarting { since: T0 }, None));
        rows.push((mode, &e, "wh", 31, S::OffRestarting { since: T0 }, Some("")));
    }
    for (mode, p, alive, age, want, command) in rows {
        let has = |c: char| alive.contains(c);
        let cx = live(has('r'), has('w'), has('h'), age);
        let got = decide(&with(mode, p.clone()), &cx);
        assert_eq!(got, want, "{mode:?} {alive} {age}");
        let line = text::state_line(&got, RUN);
        assert_eq!(line.starts_with(text::PROBLEM), command.is_some(), "{line}");
        assert_eq!(got.is_problem(), command.is_some(), "{got:?}");
        if let Some(command) = command.filter(|c| !c.is_empty()) {
            assert!(line.ends_with(command), "{line}");
            for other in ["goalcup recover", "goalcup continue", "goalcup seal"] {
                assert_eq!(line.contains(other), command.starts_with(other), "{line}");
            }
        }
        let records = matches!(want, S::Recording | S::Losing { .. } | S::WriterSlow { .. });
        assert_eq!(got.word() == S::Recording.word(), records, "{got:?}");
        if matches!(got, S::OffRestarting { .. } | S::Null { .. }) {
            assert!(line.to_lowercase().contains("free space"), "{line}");
        }
        match got {
            S::Losing { bytes, .. } => assert!(line.contains(&text::size_words(bytes))),
            // Null mode names no retry count: the only number beside its time is the 5-minute cap.
            S::Null { since } => {
                let rest = line.replace(&text::local_time(since, true), "");
                let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
                assert_eq!(digits, "5", "{line}");
            }
            _ => {}
        }
    }
}

/// R11-1: on a full disk nothing can write `status.json`, so it keeps the last good boot's dead pid
/// while the watchdog lives. Status says recording is off and asks for free space (point 6).
#[test]
fn a_full_disk_is_a_problem_that_says_free_space() {
    let st = status(Mode::Recording);
    let cx = live(false, true, true, 600);
    let state = decide(&st, &cx);
    let shown = block(&st, &state, None, None, &cx, &[state.word()]);
    assert!(shown.contains("Recording: off."), "{shown}");
    assert_eq!(shown.matches(text::PROBLEM).count(), 1, "{shown}");
    assert!(shown.to_lowercase().contains("free space"), "{shown}");
    assert!(!shown.contains(&text::problems_head(0)), "{shown}");
}

/// One `PROBLEM:` per cause, in the lines and in the block: two notes given twice and a listed
/// host also named by a note make two, the state line one more.
#[test]
fn one_problem_line_per_cause() {
    let tunnel = json!({"what": "long_tunnel", "host": "a.example.net", "why": "upload", "up": 3});
    let ca = json!({"what": "ca_refused", "host": "pinned.example.com"});
    let listed = json!({"conns": 3, "up": 10, "down": 20, "listed": "tls_refused"});
    let st = with(
        Mode::Recording,
        json!({"notes": [tunnel, ca, tunnel, ca],
            "written": {"tunnel_hosts": {"pinned.example.com": listed}}}),
    );
    for (harness, state) in [
        (true, State::Recording),
        (true, State::Recover { since: T0 }),
        (false, State::Continue { since: T0 }),
        (false, State::Stale { since: T0 }),
    ] {
        let cx = live(true, true, harness, 5);
        let want = 2 + usize::from(state.is_problem());
        let lines = problems(&st, &state, &cx);
        let marked = lines.iter().filter(|l| l.starts_with(text::PROBLEM));
        assert_eq!(marked.count(), want, "{lines:#?}");
        let shown = block(&st, &state, None, None, &cx, &[state.word()]);
        assert_eq!(shown.matches(text::PROBLEM).count(), want, "{shown}");
    }
}

/// Every note of section 4 gives its line, as do a listed tunnel, fail-closed bytes, bytes after
/// the seal and an exited agent; the `long_tunnel` fix names `seal` before `continue`.
#[test]
fn every_note_gives_its_line() {
    let st = with(
        Mode::Losing,
        json!({"notes": [
            {"what": "native_missing", "row": "transcript"},
            {"what": "native_other_device", "row": "sessions", "path": "data/sessions"},
            {"what": "long_tunnel", "host": "stream.example.net", "why": "stream", "secs": 720},
            {"what": "long_tunnel", "host": "up.example.net", "why": "upload", "up": 3_000_000},
            {"what": "ca_refused", "host": "refuses.example.com"},
            {"what": "parse_stopped", "conn": 7, "reason": "head", "at": "2026-11-07T09:10:00Z"},
            {"what": "local_model", "host": "127.0.0.1:11434"},
            {"what": "fd_limit", "limit": 256},
            {"what": "version_note", "say": "Agent 9.9 loses calls."},
            {"what": "harness_changed", "program": "/bin/agent", "before": null, "after": null},
            {"what": "brand_new_note"}],
        "written": {"mask_failclosed_bytes": 2_000_000, "tunnel_hosts": {"proxy.example.com":
            {"conns": 1, "up": 1, "down": 1, "listed": "upstream_untrusted"}}},
        "after_seal": {"bytes": 2_000_000, "hosts": ["api.example.com"]},
        "harness":
            {"pid": 1, "started": "2026-11-07T08:00:00Z", "start_id": 1, "exit": {"code": 0}}}),
    );
    let lines = problems(&st, &State::Recording, &live(true, true, true, 0));
    let exit = goalcup::watchdog::Exit::Code(0);
    for w in [
        text::native_missing("transcript", "Agent"),
        text::native_other_device("data/sessions", "Agent"),
        text::long_tunnel("stream.example.net", Some(12), 0, false),
        text::long_tunnel("up.example.net", None, 3_000_000, false),
        text::listed_tunnel("refuses.example.com", "tls_refused"),
        text::parse_stopped(None, Some(T0 - 3000)),
        text::local_model("127.0.0.1:11434"),
        text::fd_limit(Some(256)),
        "Agent 9.9 loses calls.".to_owned(),
        text::harness_changed("Agent"),
        text::unknown_note("brand_new_note"),
        text::listed_tunnel("proxy.example.com", "upstream_untrusted"),
        text::fail_closed(2_000_000),
        text::after_seal("Agent", 2_000_000, &["api.example.com".into()]),
        text::agent_exited("Agent", exit, &text::end_words(T0 + 86_400, T0), RUN),
    ] {
        assert!(lines.contains(&w), "missing {w}\nin {lines:#?}");
    }
    let tunnel = text::long_tunnel("up.example.net", None, 1, false);
    let at = |cmd: &str| tunnel.find(cmd).unwrap();
    assert!(at("goalcup seal") < at("goalcup continue"), "{tunnel}");
}

/// A session row named missing stays named, whatever other rows wrote, until a `native_found`
/// note names that row.
#[test]
fn a_missing_row_is_no_loss_once_that_row_takes_a_file() {
    let line = text::native_missing("wire", "Agent");
    let missing = json!({"what": "native_missing", "row": "wire"});
    let found = |row: &str| json!({"what": "native_found", "row": row});
    for (notes, shown) in [
        (json!([missing]), true),
        (json!([missing, found("index")]), true),
        (json!([missing, found("wire")]), false),
    ] {
        let st = with(
            Mode::Recording,
            json!({"notes": notes.clone(), "written": {"native_files": 1}}),
        );
        let lines = problems(&st, &State::Recording, &live(true, true, true, 0));
        assert_eq!(lines.contains(&line), shown, "{notes}: {lines:#?}");
    }
}

/// A sealed part is never told to seal: a long tunnel's line is worded for a part that has ended,
/// as on the end screen.
#[test]
fn a_sealed_part_is_never_told_to_seal() {
    let note = json!({"what": "long_tunnel", "host": "t.example.org", "why": "stream",
        "secs": 600});
    let st = with(Mode::Sealed, json!({"notes": [note]}));
    let lines = problems(
        &st,
        &State::Sealed { at: T0 },
        &live(false, false, false, 0),
    );
    let ended = text::long_tunnel("t.example.org", Some(10), 0, true);
    assert!(lines.contains(&ended), "{lines:#?}");
    assert!(
        !lines.iter().any(|l| l.contains("goalcup seal")),
        "{lines:#?}"
    );
}

/// The two silence lines, each only while the harness runs: no request yet past 5 minutes, and
/// the quiet line only when the session files grew 10 minutes or more after the last request, so
/// an agent waiting at its prompt gets none.
#[test]
fn request_silence_lines() {
    let harness = json!({"pid": 1, "started": "2026-11-07T10:00:00Z", "start_id": 1});
    let none = with(Mode::Recording, json!({"harness": harness}));
    let grew = |native: &str| {
        with(
            Mode::Recording,
            json!({"harness": harness,
            "written": {"model_requests": 4}, "last_request_at": "2026-11-07T10:00:00Z",
            "last_native_at": native}),
        )
    };
    // Working 10 minutes past the last request; waiting at its prompt; done after a 5-minute reply.
    let (busy, idle, long) = (
        grew("2026-11-07T10:10:00Z"),
        grew("2026-11-07T10:00:02Z"),
        grew("2026-11-07T10:05:00Z"),
    );
    let (no_req, quiet_line) = (text::no_request_yet(), text::quiet_proxy("Agent"));
    for (st, alive, age, line, shown) in [
        (&none, true, 200, &no_req, false),
        (&none, true, 301, &no_req, true),
        (&busy, true, 601, &quiet_line, true),
        (&busy, false, 601, &quiet_line, false),
        (&idle, true, 601, &quiet_line, false),
        (&long, true, 3600, &quiet_line, false),
    ] {
        let lines = problems(st, &State::Recording, &live(true, true, alive, age));
        assert_eq!(lines.contains(line), shown, "{line} {alive} {age}");
    }
}

/// A pid is alive by `kill(pid, 0)` and its start id alone, never by its program file, which
/// PRD-02's not-dumpable recorder and watchdog close to the participant.
#[test]
fn liveness() {
    let me = std::process::id();
    let start = cli::proc_start_id(me).expect("own start id");
    let mut child = Command::new("true").spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    assert!(cli::alive(me, start) && !cli::alive(me, start + 1));
    assert!(!cli::alive(dead, start) && !cli::alive(0, 0));
    let dir = tempfile::tempdir().unwrap();
    assert!(!cli::watchdog_alive(dir.path()));
    let pid_file = dir.path().join("rec/watchdog.pid");
    std::fs::create_dir(dir.path().join("rec")).unwrap();
    for (id, alive) in [(start, true), (start + 1, false)] {
        std::fs::write(&pid_file, format!("{me} {id}\n")).unwrap();
        assert_eq!(cli::watchdog_alive(dir.path()), alive);
    }
    std::fs::write(&pid_file, format!("{me}")).unwrap();
    assert_eq!(cli::watchdog_pid(dir.path()), None);
}

fn goalcup(home: &TempHome, args: &[&str]) -> Output {
    let mut cmd = Command::new(common::bin());
    home.apply(&mut cmd).args(args).env("GOALCUP_SERVER", "off");
    cmd.output().unwrap()
}

fn json_out(out: Output) -> Value {
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Exit 1 with no run or an unknown part, 3 with an unreadable `status.json`; `--json` passes the
/// three files through whole for every way of naming the part; a recording part never reads as
/// finished.
#[test]
fn status_command_reads_the_files() {
    let home = TempHome::new();
    let part = part(&home.goalcup_home());
    for args in [&["status"][..], &["status", "--json"]] {
        assert_eq!(goalcup(&home, args).status.code(), Some(1));
    }
    let run = server_json();
    put(part.parent().unwrap(), "server.json", &run);
    std::fs::create_dir_all(&part).unwrap();
    std::fs::write(part.join("status.json"), b"{not json").unwrap();
    for args in [&["status"][..], &["status", "--json"]] {
        let out = goalcup(&home, args);
        assert_eq!(out.status.code(), Some(3));
        assert!(out.stdout.is_empty());
    }
    let unknown = goalcup(&home, &["status", "e00000000000000ff"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(part.is_dir());
    let st = serde_json::to_value(status(Mode::Recording)).unwrap();
    put(&part, "status.json", &st);
    let got = json_out(goalcup(&home, &["status", "--json"]));
    assert_eq!(got, json!({"status": st, "upload": null, "run": run}));
    let upload = json!({"state": "done", "some_key_status_does_not_know": [1, 2]});
    put(&part, "upload.json", &upload);
    for name in [None, Some(ENTRY), Some(RUN)] {
        let args: Vec<&str> = ["status"]
            .into_iter()
            .chain(name)
            .chain(["--json"])
            .collect();
        let got = json_out(goalcup(&home, &args));
        let want = json!({"status": st, "upload": upload, "run": run});
        assert_eq!(got, want, "{args:?}");
    }
    let plain = goalcup(&home, &["status"]);
    assert_eq!(plain.status.code(), Some(0));
    assert!(!String::from_utf8_lossy(&plain.stdout).contains(text::FINISHED));
    assert!(!String::from_utf8_lossy(&plain.stdout).contains(text::PART_RECORDED));
}

/// The first message's path comes back in `status` for the run's first part, and only when the
/// file exists.
#[test]
fn status_shows_where_the_first_message_is() {
    let home = TempHome::new();
    let part = part(&home.goalcup_home());
    let run_dir = part.parent().unwrap();
    put(run_dir, "server.json", &server_json());
    put(&part, "status.json", &status(Mode::Recording));
    let none = goalcup(&home, &["status"]);
    assert!(!String::from_utf8_lossy(&none.stdout).contains("first-message.txt"));
    let file = run_dir.join("first-message.txt");
    std::fs::write(&file, "push\n\nprompt").unwrap();
    let shown = String::from_utf8_lossy(&goalcup(&home, &["status"]).stdout).into_owned();
    assert!(shown.contains(&file.display().to_string()), "{shown}");
}

/// A run opened but never launched (Ctrl-C after the open: no part folder) says so and names
/// `goalcup continue`, and does not send the participant to support.
#[test]
fn status_of_a_run_that_never_launched_says_so() {
    let home = TempHome::new();
    let part = part(&home.goalcup_home());
    put(part.parent().unwrap(), "server.json", &server_json());
    let out = goalcup(&home, &["status"]);
    assert_eq!(out.status.code(), Some(1));
    let all =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    assert!(all.contains(&format!("goalcup continue {RUN}")), "{all}");
    assert!(!all.contains(text::SUPPORT_ADDRESS), "{all}");
}

/// LC-3: a stopped part (no watchdog, `rec/lock` free) whose `status.json` a power loss left
/// empty names the next step, not support.
#[test]
fn status_names_the_next_step_when_status_is_torn() {
    let home = TempHome::new();
    let part = part(&home.goalcup_home());
    put(part.parent().unwrap(), "server.json", &server_json());
    std::fs::create_dir_all(part.join("rec")).unwrap();
    std::fs::write(part.join("status.json"), b"").unwrap();
    let out = goalcup(&home, &["status"]);
    assert_eq!(out.status.code(), Some(3));
    let all =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    let line = text::status_torn_stopped(&part.join("status.json"));
    assert!(all.contains(&line), "{all}");
    assert!(
        line.contains("goalcup continue") && line.contains("goalcup seal"),
        "{all}"
    );
    assert!(!all.contains(text::SUPPORT_ADDRESS), "{all}");
}

/// A sealed part shows its end screen after the block (point 6), so a recovered part's counts are
/// reachable; `--json` is unchanged.
#[test]
fn status_of_a_sealed_part_prints_the_end_screen() {
    let home = TempHome::new();
    let part = part(&home.goalcup_home());
    put(part.parent().unwrap(), "server.json", &server_json());
    let st = with(
        Mode::Sealed,
        json!({"written": {"model_requests": 905, "http_post": 905, "req_whole": 905,
                "hosts": {"api.example.com": 905}},
            "seal": {"reason": "recovered"}}),
    );
    put(&part, "status.json", &st);
    let out = goalcup(&home, &["status"]);
    assert_eq!(out.status.code(), Some(0));
    let shown = String::from_utf8_lossy(&out.stdout);
    let at = shown.find(text::PART_RECORDED).expect("end screen");
    assert!(shown[at..].contains("905") && shown[at..].contains("api.example.com"));
    let json = json_out(goalcup(&home, &["status", "--json"]));
    assert_eq!(json["status"], serde_json::to_value(&st).unwrap());
}

/// An expected `long_tunnel` note is information: no PROBLEM line, no seal-and-continue advice.
/// The same note without the flag still gives `text::long_tunnel`.
#[test]
fn an_expected_tunnel_is_not_a_problem() {
    let expected = json!({"what": "long_tunnel", "host": "t.example.net", "why": "upload",
        "up": 3, "expected": true});
    let st = with(Mode::Recording, json!({"notes": [expected]}));
    let cx = live(true, true, true, 5);
    assert!(problems(&st, &State::Recording, &cx).is_empty());
    let shown = block(&st, &State::Recording, None, None, &cx, &["recording"]);
    assert!(shown.contains("t.example.net"), "{shown}");
    for bad in [
        text::PROBLEM,
        "goalcup seal",
        "goalcup continue",
        "--record-host",
    ] {
        assert!(!shown.contains(bad), "{shown}");
    }
    let plain = json!({"what": "long_tunnel", "host": "t.example.net", "why": "upload", "up": 3});
    let st = with(Mode::Recording, json!({"notes": [plain]}));
    assert_eq!(
        problems(&st, &State::Recording, &cx),
        vec![text::long_tunnel("t.example.net", None, 3, false)]
    );
}

/// Every state line that starts `PROBLEM:` ends in something the participant can do: a command to
/// run, the support address, or the plain word that nothing is needed. So does a missing first request.
#[test]
fn every_problem_line_says_what_to_do() {
    let states = [
        S::Recover { since: T0 },
        S::Continue { since: T0 },
        S::Over { since: T0 },
        S::Stale { since: T0 },
        S::Null { since: T0 },
        S::NotAnswering { since: T0 },
        S::Losing {
            streams: 1,
            bytes: 1,
        },
        S::WriterSlow { secs: 14 },
        S::OffRestarting { since: T0 },
        S::Restarting { since: T0 },
        S::Sealed { at: T0 },
        S::Recording,
    ];
    let mut seen = 0;
    for state in states {
        // No wildcard: a new State fails to compile here until it is added to the list above.
        match state {
            S::Recover { .. }
            | S::Continue { .. }
            | S::Over { .. }
            | S::Stale { .. }
            | S::Null { .. }
            | S::NotAnswering { .. }
            | S::Losing { .. }
            | S::WriterSlow { .. }
            | S::OffRestarting { .. }
            | S::Restarting { .. }
            | S::Sealed { .. }
            | S::Recording => {}
        }
        let line = text::state_line(&state, RUN);
        if !line.starts_with(text::PROBLEM) {
            continue;
        }
        seen += 1;
        assert!(
            line.to_lowercase().contains("run:")
                || line.contains(text::SUPPORT_ADDRESS)
                || line.contains("do nothing"),
            "{line}"
        );
    }
    assert!(seen >= 5, "the variants no longer render PROBLEM lines");
    assert!(text::no_request_yet().contains("goalcup status"));
}

/// Terminal text says "goalcup" and plain words: no product jargon, no "pin" talk (usability-16).
#[test]
fn no_jargon() {
    let all = [
        text::masking(None),
        text::gap_words("pinned"),
        text::no_request_written("Agent", Some("h.example")),
    ];
    for t in &all {
        for bad in ["Goal Cup Proxy", "pinned", "pins"] {
            assert!(!t.contains(bad), "{bad:?} in {t:?}");
        }
    }
    assert!(all[2].starts_with("No model request was written."));
}

/// A missing session row with a `redirect` names the variable the build may have stopped reading.
#[test]
fn a_missing_row_with_a_redirect_names_the_variable() {
    assert_eq!(
        text::native_missing_redirect("transcripts", "Claude Code", "CLAUDE_CONFIG_DIR"),
        "goalcup has found no transcripts file for Claude Code in its goalcup home. If this build \
         no longer reads CLAUDE_CONFIG_DIR, its sessions go to your usual folder and are not \
         recorded; model requests still are."
    );
}
