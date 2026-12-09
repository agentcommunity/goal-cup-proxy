//! `goalcup seal` (PRD-10 section 1): the signal goes to the watchdog and not the recorder, the
//! recorder alone gets SIGTERM when no watchdog lives, nothing is signalled inside the harness,
//! for a sealed part or when nobody can be asked. The watchdog and recorder are shell stand-ins.
//! Facts only; no wording.

mod cli_common;
mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use cli_common::{part, put, server_json, with};
use common::home::TempHome;
use goalcup::cli::proc_start_id;
use goalcup::pipeline::status::Mode;
use serde_json::json;

/// A stand-in process, killed when dropped.
struct Stand(Child);

impl Drop for Stand {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Stand {
    fn start_id(&self) -> u64 {
        proc_start_id(self.0.id()).expect("a start id")
    }
}

/// Runs `trap '<action>' <signals>` and waits; ready once its trap is set.
fn stand_in(dir: &Path, name: &str, signals: &str, action: &str) -> Stand {
    let ready = dir.join(format!("{name}.ready"));
    let script = format!(
        "trap '{action}' {signals}; touch '{}'; while :; do sleep 0.1; done",
        ready.display()
    );
    let child = Command::new("sh").arg("-c").arg(script).spawn().unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while !ready.exists() {
        assert!(Instant::now() < until, "{name} did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    Stand(child)
}

/// One part of a run in a home: its `status.json` names `recorder` and the sealed form waits in
/// `sealed.json` for a stand-in to move into place.
struct World {
    home: TempHome,
    scratch: tempfile::TempDir,
}

impl World {
    fn new(mode: Mode) -> World {
        let w = World {
            home: TempHome::new(),
            scratch: tempfile::tempdir().unwrap(),
        };
        let dir = part(&w.home.goalcup_home());
        put(dir.parent().unwrap(), "server.json", &server_json());
        put(&dir, "status.json", &with(mode, json!({})));
        let sealed = with(
            Mode::Sealed,
            json!({"seal": {"reason": "seal_command", "workspace_head": null}}),
        );
        put(w.scratch.path(), "sealed.json", &sealed);
        w
    }

    fn dir(&self) -> PathBuf {
        part(&self.home.goalcup_home())
    }

    fn status(&self) -> PathBuf {
        self.dir().join("status.json")
    }

    /// The shell action that moves the sealed `status.json` into place.
    fn seals(&self) -> String {
        let (from, to) = (self.scratch.path().join("sealed.json"), self.status());
        let tmp = format!("{}.tmp", to.display());
        format!(
            "cp {} {tmp}; mv {tmp} {}; exit 0",
            from.display(),
            to.display()
        )
    }

    /// An action that only notes the signal in the `hit` file.
    fn notes(&self) -> String {
        format!("echo hit >> {}", self.scratch.path().join("hit").display())
    }

    fn hit(&self) -> bool {
        self.scratch.path().join("hit").exists()
    }

    /// Writes the recorder `r` into `status.json` as the part's recorder.
    fn recorder(&self, r: &Stand) {
        let st = with(
            Mode::Recording,
            json!({"pid": r.0.id(), "start_id": r.start_id()}),
        );
        put(&self.dir(), "status.json", &st);
    }

    fn watchdog(&self, w: &Stand) {
        let rec = self.dir().join("rec");
        std::fs::create_dir_all(&rec).unwrap();
        std::fs::write(
            rec.join("watchdog.pid"),
            format!("{} {}\n", w.0.id(), w.start_id()),
        )
        .unwrap();
    }

    fn goalcup(&self, args: &[&str], harness: bool) -> Output {
        let mut cmd = Command::new(common::bin());
        self.home
            .apply(&mut cmd)
            .args(args)
            .env("GOALCUP_SERVER", "off");
        cmd.env_remove("GOALCUP_TIME_LEFT_FILE")
            .stdin(Stdio::null());
        if harness {
            cmd.env("GOALCUP_TIME_LEFT_FILE", "/nowhere/upload.json");
        }
        cmd.output().unwrap()
    }

    fn sealed(&self) -> bool {
        std::fs::read_to_string(self.status()).is_ok_and(|s| s.contains("\"mode\":\"sealed\""))
    }
}

fn one_error_line(out: &Output) {
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert_eq!(err.lines().count(), 1, "stderr: {err}");
}

#[test]
fn signal_goes_to_the_watchdog_and_not_the_recorder() {
    let w = World::new(Mode::Recording);
    let rec = stand_in(w.scratch.path(), "rec", "USR1 TERM", &w.notes());
    w.recorder(&rec);
    let wd = stand_in(w.scratch.path(), "wd", "USR1", &w.seals());
    w.watchdog(&wd);
    let out = w.goalcup(&["seal", "--yes"], false);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(w.sealed() && !w.hit());
    assert!(!out.stdout.is_empty(), "the end screen is printed");
}

#[test]
fn without_a_watchdog_the_recorder_gets_sigterm() {
    let w = World::new(Mode::Recording);
    let rec = stand_in(w.scratch.path(), "rec", "TERM", &w.seals());
    w.recorder(&rec);
    let out = w.goalcup(&["seal", "--yes"], false);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(w.sealed());
}

#[test]
fn nothing_is_signalled_inside_the_harness_or_without_a_terminal() {
    let w = World::new(Mode::Recording);
    let rec = stand_in(w.scratch.path(), "rec", "USR1 TERM", &w.notes());
    w.recorder(&rec);
    let wd = stand_in(w.scratch.path(), "wd", "USR1 TERM", &w.notes());
    w.watchdog(&wd);
    one_error_line(&w.goalcup(&["seal", "--yes"], true));
    // No --yes and stdin is not a terminal.
    one_error_line(&w.goalcup(&["seal"], false));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!w.hit() && !w.sealed());
}

#[test]
fn a_sealed_or_absent_part_is_refused() {
    let w = World::new(Mode::Sealed);
    one_error_line(&w.goalcup(&["seal", "--yes"], false));
    // A part sealed in the participant's absence shows what it recorded, still with exit 1.
    put(
        &w.dir(),
        "status.json",
        &with(
            Mode::Sealed,
            json!({"written": {"model_requests": 905, "http_post": 905, "req_whole": 905,
                    "hosts": {"api.example.com": 905}},
                "seal": {"reason": "recovered"}}),
        ),
    );
    let out = w.goalcup(&["seal", "--yes"], false);
    let shown = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1));
    assert!(shown.contains(goalcup::cli::text::PART_RECORDED) && shown.contains("905"));
    assert!(!w.hit());
    one_error_line(&w.goalcup(&["seal", "--yes", "e0000000000000000"], false));
    let empty = World {
        home: TempHome::new(),
        scratch: tempfile::tempdir().unwrap(),
    };
    one_error_line(&empty.goalcup(&["seal", "--yes"], false));
}

/// A dead entry: an unsealed part file, a status naming no live recorder, `rec/lock` free. A
/// stand-in harness runs on; it traps every signal it would be sent.
fn dead_world(w: &World, harness: &Stand) {
    let dir = w.dir();
    common::records::open(
        &dir.join("rec"),
        &[goalcup_format::Record::Event {
            t: 1,
            json: br#"{"ev":"x"}"#.to_vec(),
        }],
    );
    let st = with(Mode::Recording, harness_status(harness));
    put(&dir, "status.json", &st);
}

#[test]
fn a_dead_entry_is_sealed_as_recovered_and_the_harness_is_left_alone() {
    let w = World::new(Mode::Recording);
    let harness = stand_in(w.scratch.path(), "h", "USR1 TERM INT HUP", &w.notes());
    dead_world(&w, &harness);
    let out = w.goalcup(&["seal", "--yes"], false);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(w.sealed());
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        !said.contains(&goalcup::cli::text::seal_dead_harness_unknown("Agent")),
        "{said}"
    );
    let text = std::fs::read_to_string(w.status()).unwrap();
    assert!(text.contains("\"reason\":\"recovered\""), "{text}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!w.hit(), "the harness was signalled");
}

#[test]
fn a_dead_entry_whose_lock_is_held_is_still_recording() {
    use std::os::fd::AsRawFd as _;
    let w = World::new(Mode::Recording);
    let harness = stand_in(w.scratch.path(), "h", "USR1 TERM", &w.notes());
    dead_world(&w, &harness);
    let lock = std::fs::File::create(w.dir().join("rec").join("lock")).unwrap();
    // SAFETY: `lock` is open for the whole test.
    assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) }, 0);
    one_error_line(&w.goalcup(&["seal", "--yes"], false));
    assert!(!w.sealed());
}

/// LC-3: a dead entry whose `status.json` a power loss left empty is closed as any dead entry.
#[test]
fn seal_closes_a_dead_part_whose_status_is_torn() {
    let w = World::new(Mode::Recording);
    let harness = stand_in(w.scratch.path(), "h", "USR1 TERM INT HUP", &w.notes());
    dead_world(&w, &harness);
    std::fs::write(w.status(), b"").unwrap();
    let out = w.goalcup(&["seal", "--yes"], false);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    // The harness's pid is unknown, so the participant is told it may still be running.
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains(&goalcup::cli::text::seal_dead_harness_unknown("Agent")),
        "{said}"
    );
    let seal = common::records::read_back(&w.dir().join("rec"))
        .into_iter()
        .filter_map(|r| match r {
            goalcup_format::Record::Event { json, .. } => {
                serde_json::from_slice::<serde_json::Value>(&json).ok()
            }
            _ => None,
        })
        .rfind(|e| e["ev"] == "seal")
        .expect("a seal event");
    assert_eq!(seal["reason"], "recovered");
}

/// `goalcup seal` on a terminal, answered no: the exit code and all it printed.
fn asked_no(w: &World) -> (Option<i32>, String) {
    let mut cmd = Command::new(common::bin());
    w.home.apply(&mut cmd).arg("seal");
    cmd.env("GOALCUP_SERVER", "off")
        .env_remove("GOALCUP_TIME_LEFT_FILE");
    common::tty::run(cmd, "n\n")
}

/// A status naming `harness` as the part's running harness.
fn harness_status(harness: &Stand) -> serde_json::Value {
    json!({"harness": {"pid": harness.0.id(), "start_id": harness.start_id(),
        "started": "2026-11-07T10:00:00Z", "exit": null}})
}

/// A recording part whose harness runs under a live watchdog; gives both stand-ins.
fn watched_world(w: &World) -> (Stand, Stand) {
    let harness = stand_in(w.scratch.path(), "h", "USR1 TERM INT HUP", &w.notes());
    let wd = stand_in(w.scratch.path(), "wd", "USR1 TERM", &w.notes());
    put(
        &w.dir(),
        "status.json",
        &with(Mode::Recording, harness_status(&harness)),
    );
    w.watchdog(&wd);
    (harness, wd)
}

/// The question says seal stops the harness only where it does: under the watchdog that started
/// it. A no there changes nothing and says the part still records.
#[test]
fn the_question_names_a_harness_its_watchdog_will_stop() {
    let w = World::new(Mode::Recording);
    let _stands = watched_world(&w);
    let (code, said) = asked_no(&w);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("Sure? This stops Agent and ends this part. [y/N] "),
        "{said}"
    );
    assert!(
        said.contains("Nothing was changed. The part is still recording."),
        "{said}"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(!w.hit() && !w.sealed());
}

/// A watchdog `goalcup recover` started leaves the harness running when the part is sealed, and
/// its log line says it is one: the question does not say it stops the harness.
#[test]
fn the_question_does_not_name_a_harness_under_a_recovered_watchdog() {
    let w = World::new(Mode::Recording);
    let _stands = watched_world(&w);
    goalcup::cli::log::line(&w.dir(), "watchdog_started", &[]);
    goalcup::cli::log::line(&w.dir(), "watchdog_recovered", &[]);
    let (code, said) = asked_no(&w);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("Sure? This ends this part. [y/N] "), "{said}");
    assert!(!said.contains("stops"), "{said}");
    assert!(said.contains("The part is still recording."), "{said}");
}

/// A dead part whose harness runs on: seal leaves that harness alone, so the question does not
/// say it stops it, and a no does not say the part still records.
#[test]
fn the_question_does_not_promise_to_stop_a_harness_seal_leaves_running() {
    let w = World::new(Mode::Recording);
    let harness = stand_in(w.scratch.path(), "h", "USR1 TERM INT HUP", &w.notes());
    dead_world(&w, &harness);
    let (code, said) = asked_no(&w);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("Sure? This ends this part. [y/N] "), "{said}");
    assert!(
        !said.contains("stops") && !said.contains("still recording"),
        "{said}"
    );
    assert!(said.contains("Nothing was changed."), "{said}");
    assert!(!w.hit() && !w.sealed());
}
