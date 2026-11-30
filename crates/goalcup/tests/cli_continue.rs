//! `goalcup continue` (PRD-10 section 3.1): the resume rule from the parts' `status.json` files,
//! a live harness or recorder from the last part, a changed connector or host file, and the call
//! to the fake Worker. Facts only; no wording.

mod cli_common;
mod common;

use std::path::PathBuf;

use cli_common::{Stand, put, with};
use common::home::TempHome;
use common::worker::{CREDENTIAL, FakeWorker, Inject, RUN_ID, Route};
use goalcup::cli::EntryFacts;
use goalcup::cli::approve::Stop;
use goalcup::cli::continue_run::{Args, prepare, resume_from_files};
use goalcup::cli::start::Ready;
use goalcup::cli::text;
use goalcup::connector::{Decision, Source};
use goalcup::pipeline::status::Mode;
use serde_json::{Value, json};

const DEAD_SERVER: &str = "http://127.0.0.1:1";

fn e(n: u32) -> String {
    format!("e{n:016x}")
}

/// One run in a temporary home, parts added by hand.
struct World {
    t: TempHome,
    project: PathBuf,
    connector: PathBuf,
    parts: Vec<Value>,
    server: Option<String>,
}

impl World {
    fn new(server: Option<String>) -> World {
        let t = TempHome::new();
        let project = t.home().join("p");
        std::fs::create_dir_all(&project).unwrap();
        let connector = t.home().join("tester.toml");
        let body = "id = \"tester\"\nname = \"Tester\"\nprogram = \"true\"\nargs = [\"go\"]\n\
            resume = [\"--resume\"]\nskills_dir = \"{home}/skills\"\nfirst_screen = \"Go.\"\n";
        std::fs::write(&connector, body).unwrap();
        let w = World {
            t,
            project,
            connector,
            parts: Vec::new(),
            server,
        };
        std::fs::create_dir_all(w.run_dir()).unwrap();
        std::fs::write(w.run_dir().join("credential"), CREDENTIAL).unwrap();
        w
    }

    fn gc(&self) -> PathBuf {
        self.t.home().join("b/gc")
    }

    fn run_dir(&self) -> PathBuf {
        self.gc().join("runs").join(RUN_ID)
    }

    /// Adds part `n` with `status` as its `status.json` (none writes no file) and saves
    /// `server.json`.
    fn part(&mut self, n: u32, resumed: bool, status: Option<Value>) {
        let dir = self.run_dir().join(e(n));
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(s) = status {
            let st = with(Mode::Recording, s);
            put(&dir, "status.json", &st);
        }
        self.parts
            .push(json!({"id": e(n), "harness_version": null, "resumed": resumed}));
        self.save();
    }

    fn sealed(written: Value) -> Value {
        json!({"mode": "sealed", "written": written})
    }

    fn save(&self) {
        let sj = json!({"v": 1, "server": self.server, "run": RUN_ID, "mode": "practice",
            "deadline": null, "repo": null, "hosts_file": null, "entries": self.parts,
            "connector": {"id": "tester", "name": "Tester",
                "source": self.connector.display().to_string()}});
        put(&self.run_dir(), "server.json", &sj);
    }

    fn server_json(&self) -> Vec<u8> {
        std::fs::read(self.run_dir().join("server.json")).unwrap()
    }

    /// The ids of the run's parts, as `server.json` lists them.
    fn ids(&self) -> Vec<Value> {
        let sj: Value = serde_json::from_slice(&self.server_json()).unwrap();
        let parts = sj["entries"].as_array().unwrap().iter();
        parts.map(|p| p["id"].clone()).collect()
    }

    fn folders(&self) -> usize {
        std::fs::read_dir(self.run_dir())
            .unwrap()
            .filter(|d| d.as_ref().unwrap().path().is_dir())
            .count()
    }

    fn prepare(&self) -> Result<Ready, Stop> {
        let a = Args { run: None };
        let vars = [("PATH".to_owned(), std::env::var("PATH").unwrap_or_default())].into();
        prepare(&a, &self.gc(), &self.project, &vars, &mut Vec::new())
    }

    /// Makes the connector's program a script with `body`.
    fn program(&self, body: &str) {
        let script = self.t.home().join("tester-bin");
        std::fs::write(&script, body).unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let toml = std::fs::read_to_string(&self.connector).unwrap();
        let program = format!("program = \"{}\"", script.display());
        std::fs::write(
            &self.connector,
            toml.replace("program = \"true\"", &program),
        )
        .unwrap();
    }

    fn resume(&self) -> bool {
        let parts = serde_json::from_slice::<Value>(&self.server_json()).unwrap();
        let entries: Vec<EntryFacts> = serde_json::from_value(parts["entries"].clone()).unwrap();
        resume_from_files(&self.run_dir(), &entries)
    }
}

/// A resumed part whose harness ran `secs` and exited with `exit`.
fn ran(secs: u64, exit: Value) -> Value {
    let (start, end) = (cli_common::T0 - secs, cli_common::T0);
    let stamp = |t: u64| {
        let s = t % 86_400;
        format!(
            "2026-11-07T{:02}:{:02}:{:02}Z",
            s / 3600,
            s / 60 % 60,
            s % 60
        )
    };
    json!({"mode": "sealed", "updated": stamp(end), "written": {},
        "harness": {"pid": 1, "started": stamp(start), "start_id": 1, "exit": exit}})
}

#[test]
fn the_resume_rule_follows_written_counts_alone() {
    let counted = |written: Value| {
        let mut w = World::new(None);
        w.part(1, false, Some(World::sealed(written)));
        // Session files on disk with nothing counted do not make a conversation (HF6).
        std::fs::write(w.run_dir().join(e(1)).join("session.jsonl"), "{}").unwrap();
        w.resume()
    };
    assert!(counted(json!({"model_requests": 3})));
    assert!(counted(json!({"native_files": 2})));
    assert!(!counted(json!({})));
    assert!(!counted(json!({"model_requests": 0, "native_files": 0})));
}

#[test]
fn a_resume_that_failed_at_once_opens_a_new_session() {
    let after = |resumed: bool, secs: u64, exit: Value| {
        let mut w = World::new(None);
        w.part(1, false, Some(World::sealed(json!({"model_requests": 5}))));
        w.part(2, resumed, Some(ran(secs, exit)));
        w.resume()
    };
    assert!(!after(true, 5, json!({"code": 1})));
    // Not a resume, a clean exit, a kill, or a harness that ran: the rule does not apply.
    assert!(after(false, 5, json!({"code": 1})));
    assert!(after(true, 5, json!({"code": 0})));
    assert!(after(true, 5, json!({"signal": 9})));
    assert!(after(true, 600, json!({"code": 1})));
}

#[test]
fn a_harness_still_running_from_the_last_part_starts_nothing() {
    let harness = Stand::new();
    let mut w = World::new(Some(DEAD_SERVER.into()));
    let running = json!({"harness": {"pid": harness.0.id(), "started": "2026-11-07T10:00:00Z",
        "start_id": harness.alive_as()["start_id"], "exit": null}});
    w.part(1, false, Some(running));
    let before = w.server_json();
    let stop = w.prepare().err().expect("refused");
    assert_eq!(stop.code, 1);
    assert_eq!(w.server_json(), before);
    assert_eq!(w.folders(), 1);
}

#[test]
fn a_part_whose_recorder_lives_is_left_recording() {
    let recorder = Stand::new();
    let mut w = World::new(Some(DEAD_SERVER.into()));
    w.part(1, false, Some(recorder.alive_as()));
    let before = w.server_json();
    let stop = w.prepare().err().expect("refused");
    assert_eq!(stop.code, 1);
    assert_eq!(w.server_json(), before);
    assert_eq!(w.folders(), 1);
}

/// A run started with a connector file and a host list continues with no flags, using both files.
#[test]
fn the_first_parts_connector_and_host_list_are_used_again() {
    let worker = FakeWorker::start();
    next_part(&worker);
    let mut w = World::new(Some(worker.url()));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 1}))));
    let hosts = w.t.home().join("hosts.toml");
    std::fs::write(&hosts, "provider = [\"llm.example.com\"]\n").unwrap();
    let mut sj: Value = serde_json::from_slice(&w.server_json()).unwrap();
    sj["hosts_file"] = json!(hosts.to_string_lossy());
    put(&w.run_dir(), "server.json", &sj);
    let ready = w.prepare().unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(ready.plan.connector.id, "tester");
    assert!(matches!(
        ready.plan.hosts.decide("llm.example.com"),
        Decision::Listed {
            source: Source::Shared,
            ..
        }
    ));
}

#[test]
fn a_changed_connector_file_is_refused_before_any_server_call() {
    for case in ["other id", "hosts gone"] {
        let mut w = World::new(Some(DEAD_SERVER.into()));
        w.part(1, false, Some(World::sealed(json!({"model_requests": 1}))));
        if case == "other id" {
            let toml = std::fs::read_to_string(&w.connector).unwrap();
            let other = toml.replace("id = \"tester\"", "id = \"other\"");
            std::fs::write(&w.connector, other).unwrap();
        } else {
            let mut sj: Value = serde_json::from_slice(&w.server_json()).unwrap();
            sj["hosts_file"] = json!(w.t.home().join("gone.toml").to_string_lossy());
            put(&w.run_dir(), "server.json", &sj);
        }
        let before = w.server_json();
        let stop = w.prepare().err().expect("refused");
        // A server call to the dead address would end with code 3.
        assert_eq!(stop.code, 1, "{case}: {}", stop.text);
        assert_eq!(w.server_json(), before);
        assert_eq!(w.folders(), 1);
    }
}

#[test]
fn a_different_folder_is_refused_and_a_part_with_no_recorded_folder_is_not() {
    let mut w = World::new(Some(DEAD_SERVER.into()));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 1}))));
    let elsewhere = w.t.home().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    w.parts[0]["workspace"] = json!(elsewhere.to_string_lossy());
    w.save();
    let (before, folders) = (w.server_json(), w.folders());
    let stop = w.prepare().err().expect("refused");
    assert_eq!(stop.code, 1);
    assert!(
        stop.text.contains(&*elsewhere.to_string_lossy()),
        "{}",
        stop.text
    );
    assert_eq!((w.server_json(), w.folders()), (before, folders));
}

#[test]
fn the_same_folder_or_no_recorded_folder_is_continued() {
    // None: an old server.json has no workspace, so there is nothing to compare. "dot": the
    // same folder spelled with a dot is the same folder. "gone": a moved or renamed folder
    // cannot be gone back to, so the run goes on here.
    for case in ["none", "dot", "gone"] {
        let worker = FakeWorker::start();
        next_part(&worker);
        let mut w = World::new(Some(worker.url()));
        w.part(1, false, Some(World::sealed(json!({"model_requests": 1}))));
        let recorded = match case {
            "dot" => Some(w.project.join(".")),
            "gone" => Some(w.t.home().join("gone")),
            _ => None,
        };
        if let Some(r) = recorded {
            w.parts[0]["workspace"] = json!(r.to_string_lossy());
            w.save();
        }
        w.prepare().unwrap_or_else(|s| panic!("{}", s.text));
    }
}

/// The fake Worker's answer to the continue call: part 2, 3600 s left.
fn next_part(w: &FakeWorker) {
    let answer = json!({"run_id": RUN_ID, "entry_id": e(2), "segment": 1,
        "official_start": "2026-11-06T10:00:00Z", "deadline_at": "2026-11-06T12:00:00Z",
        "seconds_left": 3600});
    w.inject(
        Route::Continue,
        Inject {
            answer: Some((201, answer)),
            ..Inject::default()
        },
    );
}

#[test]
fn continue_adds_the_next_part_and_resumes_the_session() {
    let worker = FakeWorker::start();
    next_part(&worker);
    let mut w = World::new(Some(worker.url()));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    let ready = w.prepare().unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(ready.facts.run, RUN_ID);
    assert_eq!(
        (ready.facts.entry.as_str(), ready.facts.segment),
        (&*e(2), 1)
    );
    assert_eq!(ready.facts.entry_dir, w.run_dir().join(e(2)));
    assert!(ready.plan.argv.contains(&"--resume".to_owned()));
    let left = ready.facts.deadline.unwrap() - ready.facts.local_wall;
    assert!(left.abs_diff(3_600_000) < 1_000, "{left}");
    let sj: Value = serde_json::from_slice(&w.server_json()).unwrap();
    let last = sj["entries"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(
        (last["id"].clone(), last["resumed"].clone()),
        (json!(e(2)), json!(true))
    );
    assert_eq!(sj["entries"].as_array().unwrap().len(), 2);
}

/// G34: continue adds the arguments too, after `resume`.
#[test]
fn continue_adds_the_no_prompts_args_after_the_setup_yes() {
    let worker = FakeWorker::start();
    next_part(&worker);
    let mut w = World::new(Some(worker.url()));
    let toml = std::fs::read_to_string(&w.connector).unwrap();
    std::fs::write(&w.connector, toml + "no_prompts_args = [\"--no-asking\"]\n").unwrap();
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    let setup = json!({"v": 1, "harness": "tester", "prompts_off": true});
    put(&w.gc(), "setup.json", &setup);
    let ready = w.prepare().unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(ready.plan.argv, ["go", "--resume", "--no-asking"]);
}

#[test]
fn a_part_that_recorded_nothing_starts_a_new_session() {
    let worker = FakeWorker::start();
    next_part(&worker);
    let mut w = World::new(Some(worker.url()));
    w.part(1, false, Some(World::sealed(json!({}))));
    let ready = w.prepare().unwrap_or_else(|s| panic!("{}", s.text));
    assert!(!ready.plan.argv.contains(&"--resume".to_owned()));
}

#[test]
fn a_run_whose_time_is_up_is_not_continued() {
    let worker = FakeWorker::start();
    worker.inject(
        Route::Continue,
        Inject {
            answer: Some((410, json!({"error": "closed"}))),
            ..Inject::default()
        },
    );
    let mut w = World::new(Some(worker.url()));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    let before = w.server_json();
    let stop = w.prepare().err().expect("refused");
    assert_eq!(stop.code, 1);
    assert!(stop.text.ends_with("run: goalcup upload"), "{}", stop.text);
    assert_eq!(w.server_json(), before);
    assert_eq!(w.folders(), 1);
}

/// A refused continue of an older run leaves the newer run the one a plain `goalcup continue` or
/// `goalcup status` picks.
#[test]
fn a_refused_continue_of_an_older_run_leaves_the_newer_run_the_newest() {
    let worker = FakeWorker::start();
    let closed = Some((410, json!({"error": "closed"})));
    worker.inject(
        Route::Continue,
        Inject {
            answer: closed,
            ..Inject::default()
        },
    );
    let mut w = World::new(Some(worker.url()));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    let newer = w.gc().join("runs/r00000000000000b2");
    std::fs::create_dir_all(&newer).unwrap();
    std::fs::copy(w.run_dir().join("server.json"), newer.join("server.json")).unwrap();
    let now = std::time::SystemTime::now();
    for (dir, ago) in [(w.run_dir(), 120), (newer, 60)] {
        let file = std::fs::File::options()
            .write(true)
            .open(dir.join("server.json"));
        let at = now - std::time::Duration::from_secs(ago);
        file.unwrap().set_modified(at).unwrap();
    }
    let a = Args { run: Some(RUN_ID) };
    let vars = [("PATH".to_owned(), std::env::var("PATH").unwrap_or_default())].into();
    let stop = prepare(&a, &w.gc(), &w.project, &vars, &mut Vec::new())
        .err()
        .expect("refused");
    assert_eq!((stop.code, stop.text.as_str()), (1, text::TIME_UP));
    let picked = goalcup::cli::find(&w.gc(), None).unwrap();
    assert_eq!(picked.run, "r00000000000000b2");
}

/// Runs the real `goalcup continue` in `w` against `worker`, which stores the part and drops the
/// reply, and presses Ctrl-C during the retries: the reply is lost.
fn lose_the_reply(w: &World, worker: &FakeWorker) {
    use std::process::{Command, Stdio};
    let lost = Inject {
        drop_after_commit: true,
        ..Inject::default()
    };
    worker.inject(Route::Continue, lost);
    let mut child = Command::new(env!("CARGO_BIN_EXE_goalcup"))
        .arg("continue")
        .current_dir(&w.project)
        .env("GOALCUP_HOME", w.gc())
        .env("HOME", w.t.home())
        .env("XDG_CONFIG_HOME", w.t.home())
        .envs(common::home::OFF_RUN.map(|k| (k, ""))) // empty: no proxy, not inside a run
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let held = worker.entries().len();
    // This relies on the client's first retry waiting 5 s (`approve::send`, no `Retry-After`): a
    // retry would get the part and launch, and this loop sends Ctrl-C within 20 ms of the commit.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while worker.entries().len() == held {
        if let Some(status) = child.try_wait().unwrap() {
            let mut err = String::new();
            std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut err).unwrap();
            panic!("continue ended before its call ({status}): {err}");
        }
        assert!(std::time::Instant::now() < until, "no continue call came");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // SAFETY: a signal to the child this test started and has not reaped.
    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGINT) };
    assert!(!child.wait().unwrap().success());
}

#[test]
fn a_lost_continue_reply_is_the_same_part_at_the_next_continue() {
    let worker = FakeWorker::start();
    let mut w = World::new(Some(worker.url()));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    lose_the_reply(&w, &worker);
    assert_eq!(w.folders(), 1);
    let ready = w.prepare().unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(
        (ready.facts.entry.as_str(), ready.facts.segment),
        (&*e(2), 1)
    );
    // One part on this computer and on the server, and one launch.
    assert_eq!(w.ids(), [json!(e(1)), json!(e(2))]);
    assert_eq!(worker.entries(), w.ids());
    assert_eq!(w.folders(), 2);
}

/// A copy of the run folder on another computer, taken before the run went on, asks with its own id.
#[test]
fn a_copied_run_folder_that_sends_a_different_id_still_gets_409() {
    let worker = FakeWorker::start();
    let [mut w, mut copy] = [(); 2].map(|()| World::new(Some(worker.url())));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    copy.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    drop(w.prepare().unwrap_or_else(|s| panic!("{}", s.text)));
    let stop = copy.prepare().err().expect("refused");
    assert_eq!((stop.code, stop.text.as_str()), (1, text::ELSEWHERE));
    assert_eq!(worker.entries().len(), 2);
}

#[test]
fn a_replay_with_no_time_left_launches_nothing() {
    let worker = FakeWorker::start();
    let mut w = World::new(Some(worker.url()));
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    lose_the_reply(&w, &worker);
    worker.set_stop(true);
    let before = w.ids();
    let stop = w.prepare().err().expect("refused");
    assert_eq!((stop.code, stop.text.as_str()), (1, text::TIME_UP));
    assert_eq!((w.ids(), w.folders()), (before, 1));
}

/// The participant is told before the wait that the server is being asked, and, when no answer
/// came, to run continue again; a refusal from the server does not say so.
#[test]
fn a_continue_says_it_asks_and_to_ask_again_when_no_answer_came() {
    let ask = |answer: (u16, Value)| {
        let worker = FakeWorker::start();
        let answer = Some(answer);
        worker.inject(
            Route::Continue,
            Inject {
                answer,
                ..Inject::default()
            },
        );
        let mut w = World::new(Some(worker.url()));
        w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
        let a = Args { run: None };
        let vars = [("PATH".to_owned(), std::env::var("PATH").unwrap_or_default())].into();
        let mut out = Vec::new();
        let stop = prepare(&a, &w.gc(), &w.project, &vars, &mut out)
            .err()
            .expect("stopped");
        (stop, String::from_utf8(out).unwrap())
    };
    // A success this goalcup cannot read: the part may be stored, and its reply is lost.
    let (stop, out) = ask((201, json!({"run_id": RUN_ID})));
    assert!(out.contains(text::ASKING_SERVER), "{out}");
    assert_eq!(stop.code, 3);
    assert!(stop.text.contains(text::CONTINUE_AGAIN), "{}", stop.text);
    let (stop, _) = ask((409, json!({"error": "conflict"})));
    assert!(!stop.text.contains(text::CONTINUE_AGAIN), "{}", stop.text);
}

/// What `continue` prints for a run of `mode` naming `repo` whose start was stopped with Ctrl-C
/// after the open (no part folder, no `first-message.txt`).
fn shown(mode: &str, repo: Option<&str>) -> String {
    let mut w = World::new(None);
    w.part(1, false, None);
    std::fs::remove_dir_all(w.run_dir().join(e(1))).unwrap();
    printed(&w, mode, repo)
}

/// What `continue` prints for `w` as a run of `mode` naming `repo`. A built-in connector on an
/// empty PATH: nothing real runs and no clipboard tool is found.
fn printed(w: &World, mode: &str, repo: Option<&str>) -> String {
    std::fs::write(w.project.join(".env.local"), "GH_TOKEN=x\n").unwrap();
    let mut sj: Value = serde_json::from_slice(&w.server_json()).unwrap();
    sj["mode"] = json!(mode);
    sj["repo"] = json!(repo);
    sj["connector"] = json!({"id": "codex-cli", "name": "Codex", "source": "builtin"});
    put(&w.run_dir(), "server.json", &sj);
    let bin = w.t.home().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let vars = [("PATH".to_owned(), bin.display().to_string())].into();
    let a = Args { run: None };
    let mut out = Vec::new();
    prepare(&a, &w.gc(), &w.project, &vars, &mut out).unwrap_or_else(|s| panic!("{}", s.text));
    String::from_utf8(out).unwrap()
}

#[test]
fn the_push_lines_come_back_after_a_ctrl_c_after_the_open() {
    let said = shown("competition", Some("a/b"));
    assert!(said.contains(text::PUSH_FRAME), "{said}");
    assert!(said.contains(text::PROMPT_AFTER_PUSH), "{said}");
    assert!(said.contains("https://github.com/a/b"), "{said}");
    let said = shown("practice", None);
    assert!(!said.contains(text::PUSH_FRAME), "{said}");
}

/// D73: the first message (or the push lines) comes back only while no model request was written,
/// resumed or not. After one, continue says to type only "keep going", also when the resume failed
/// at once and a new conversation opens.
#[test]
fn the_first_message_comes_back_only_while_no_model_request_was_written() {
    let after = |parts: &[(bool, Value)]| {
        let mut w = World::new(None);
        for (n, (resumed, st)) in (1..).zip(parts) {
            w.part(n, *resumed, Some(st.clone()));
        }
        let file = w.run_dir().join("first-message.txt");
        std::fs::write(&file, "Push to https://github.com/a/b\n\nBuild it.").unwrap();
        (
            printed(&w, "competition", Some("a/b")),
            file.display().to_string(),
        )
    };
    let requests = World::sealed(json!({"model_requests": 5}));
    let (out, file) = after(&[
        (false, requests.clone()),
        (true, ran(5, json!({"code": 1}))),
    ]);
    assert!(
        out.contains(text::KEEP_GOING) && !out.contains(&file),
        "failed resume: {out}"
    );
    let (out, file) = after(&[(false, requests)]);
    assert!(
        out.contains(text::KEEP_GOING) && !out.contains(&file),
        "resumed: {out}"
    );
    let (out, file) = after(&[(false, World::sealed(json!({"native_files": 2})))]);
    assert!(
        out.contains(&file) && !out.contains(text::KEEP_GOING),
        "session file only: {out}"
    );
}

/// A build that changed since the last part is said and recorded as one `version_read` note.
#[test]
fn a_changed_version_at_continue_is_a_note() {
    let worker = FakeWorker::start();
    next_part(&worker);
    let mut w = World::new(Some(worker.url()));
    w.program("#!/bin/sh\necho tester 1.2.4\n");
    w.part(1, false, Some(World::sealed(json!({"model_requests": 1}))));
    w.parts[0]["harness_version"] = json!("tester 1.2.3");
    w.save();
    let a = Args { run: None };
    let vars = [("PATH".to_owned(), std::env::var("PATH").unwrap_or_default())].into();
    let mut out = Vec::new();
    let ready =
        prepare(&a, &w.gc(), &w.project, &vars, &mut out).unwrap_or_else(|s| panic!("{}", s.text));
    let notes: Vec<&Value> = (ready.facts.notes.iter())
        .filter(|n| n["what"] == "version_read")
        .collect();
    let want = json!({"ev": "note", "what": "version_read", "line": "tester 1.2.4",
        "version": "1.2.4", "before": "1.2.3"});
    assert_eq!(notes, [&want]);
    let shown = String::from_utf8(out).unwrap();
    let updated = text::updated("Tester", "tester 1.2.3", "tester 1.2.4");
    assert!(shown.contains(&updated), "{shown}");
}

/// An unreadable harness version goes up on the continue call as the string "unknown", never null.
#[test]
fn an_unread_harness_version_is_sent_as_unknown_on_the_continue_call() {
    use std::io::{BufRead, BufReader, Read, Write};
    let (listener, addr) = common::ports::held();
    let seen = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut r = BufReader::new(stream);
        let mut len = 0usize;
        loop {
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            if let Some((k, v)) = line.split_once(':')
                && k.eq_ignore_ascii_case("content-length")
            {
                len = v.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; len];
        r.read_exact(&mut body).unwrap();
        let answer = json!({"run_id": RUN_ID, "entry_id": e(2), "segment": 1,
            "official_start": "2026-11-06T10:00:00Z", "deadline_at": "2026-11-06T12:00:00Z",
            "seconds_left": 3600})
        .to_string();
        let reply = format!(
            "HTTP/1.1 201 Created\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
            answer.len()
        );
        r.get_mut().write_all(reply.as_bytes()).unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()
    });
    let mut w = World::new(Some(format!("http://{addr}")));
    // A program whose version probe fails: the version is unread.
    w.program("#!/bin/sh\nexit 1\n");
    w.part(1, false, Some(World::sealed(json!({"model_requests": 2}))));
    w.prepare().unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(seen.join().unwrap()["harness_version"], json!("unknown"));
    let log = w.run_dir().join(e(2)).join("goalcup.log");
    let log = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(log.contains("version_unread"), "{log}");
}

/// Continues a run started on 1.0 as `opencode2-cli`, whose last part wrote `written`, with a
/// fake `opencode` that prints `line`.
fn continue_opencode2(line: &str, written: Value) -> Result<Ready, Stop> {
    let worker = FakeWorker::start();
    next_part(&worker);
    let mut w = World::new(Some(worker.url()));
    let bin = w.t.home().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = bin.join("opencode");
    std::fs::write(&fake, format!("#!/bin/sh\necho {line}\n")).unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    w.part(1, false, Some(World::sealed(written)));
    // The 1.0 run's home, which holds its sign-in and sessions.
    std::fs::create_dir_all(w.gc().join("homes/opencode2-cli")).unwrap();
    let mut sj: Value = serde_json::from_slice(&w.server_json()).unwrap();
    sj["connector"] = json!({"id": "opencode2-cli", "name": "OpenCode", "source": "builtin"});
    put(&w.run_dir(), "server.json", &sj);
    let a = Args { run: None };
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let vars = [("PATH".to_owned(), path)].into();
    prepare(&a, &w.gc(), &w.project, &vars, &mut Vec::new())
}

/// A run started on 1.0 as `opencode2-cli` continues as `opencode-cli`, the one OpenCode connector.
#[test]
fn an_opencode2_run_continues_as_opencode() {
    let ready = continue_opencode2("opencode v2.2.2", json!({"model_requests": 1}))
        .unwrap_or_else(|s| panic!("{}", s.text));
    assert_eq!(ready.plan.connector.id, "opencode-cli");
    // It goes on in the 1.0 home, which holds its sign-in and sessions.
    assert!(
        ready.plan.home.ends_with("homes/opencode2-cli"),
        "{:?}",
        ready.plan.home
    );
    assert_eq!(
        ready.plan.harness_version.as_deref(),
        Some("opencode v2.2.2")
    );
}

/// No version refuses a continue, also when it opens a new session (resume off): a 1.x build on a
/// run started as the 2.x id gets the 1.x rules.
#[test]
fn a_continue_without_resume_is_never_refused_on_version() {
    let ready =
        continue_opencode2("opencode 1.19.5", json!({})).unwrap_or_else(|s| panic!("{}", s.text));
    assert!(!ready.plan.argv.contains(&"--continue".to_owned()));
    assert_eq!(
        (&ready.plan.refusal, ready.plan.version_row.as_deref()),
        (&None, Some("1.x"))
    );
}
