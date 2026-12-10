//! `goalcup setup` without questions (PRD-10 section 7, acceptance 6, seam S15): no terminal means
//! no question, no open and no write; `--yes` writes only into the isolated home and prints it as
//! the last folder path; no `goalcup mcp` text and no `PROBLEM:` line; `--record-host` refuses an
//! IP, a loopback name and a `never` host. Facts only: exit codes, trees, parsed settings files.
//! With a terminal (a pty): Enter takes the saved harness, an `n` answer still writes `update_off`.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::home::{TempHome, guard};
use goalcup::cli::{isolated_home, record_hosts, setup_json, text};
use goalcup::connector::{self, Connector, Decision, HostList, builtin};
use serde_json::Value;

/// The first built-in connector with `update_off` and `no_prompts` rows, all in JSON or TOML
/// files, which the test parses back.
fn connector() -> Connector {
    let parsed = |c: &Connector| {
        let mut rows = c.update_off.iter().chain(&c.no_prompts);
        rows.all(|r| r.file.ends_with(".json") || r.file.ends_with(".toml"))
    };
    builtin::CONNECTORS
        .iter()
        .map(|(id, _)| connector::load(id, None).expect("a built-in connector loads"))
        .find(|c| !c.update_off.is_empty() && !c.no_prompts.is_empty() && parsed(c))
        .expect("a built-in connector with both kinds of rows")
}

/// A folder outside both homes holding `bin/<program>`, a fake harness that logs its arguments.
struct Fake(tempfile::TempDir);

impl Fake {
    fn new(program: &str) -> Fake {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let log = dir.path().join("argv.log").display().to_string();
        let script = format!("#!/bin/sh\necho \"$*\" >> '{log}'\necho 'fake 9.9.9'\n");
        fs::write(bin.join(program), script).unwrap();
        fs::set_permissions(bin.join(program), fs::Permissions::from_mode(0o755)).unwrap();
        Fake(dir)
    }

    fn path(&self) -> String {
        format!("{}:/usr/bin:/bin", self.0.path().join("bin").display())
    }

    fn argv(&self) -> Vec<String> {
        let log = fs::read_to_string(self.0.path().join("argv.log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
    }
}

fn setup(home: &TempHome, path: &str, args: &[&str]) -> (Output, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_goalcup"));
    home.apply(&mut cmd)
        .env("GOALCUP_SERVER", "off")
        .env("PATH", path);
    let out = cmd.arg("setup").args(args).current_dir(home.home());
    let out = out.stdin(Stdio::null()).output().expect("goalcup runs");
    let all = format!("{}{}", lossy(&out.stdout), lossy(&out.stderr));
    (out, all)
}

/// `setup` with `envs` set (over the clean proxy environment `apply` leaves).
fn setup_env(
    home: &TempHome,
    path: &str,
    args: &[&str],
    envs: &[(&str, &str)],
) -> (Output, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_goalcup"));
    home.apply(&mut cmd)
        .env("GOALCUP_SERVER", "off")
        .env("PATH", path);
    cmd.envs(envs.iter().copied());
    let out = cmd.arg("setup").args(args).current_dir(home.home());
    let out = out.stdin(Stdio::null()).output().expect("goalcup runs");
    let all = format!("{}{}", lossy(&out.stdout), lossy(&out.stderr));
    (out, all)
}

/// Like `setup`, but stdin and stdout are a pty holding `typed`; gives the exit code and output.
fn setup_tty(home: &TempHome, path: &str, args: &[&str], typed: &str) -> (Option<i32>, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_goalcup"));
    home.apply(&mut cmd)
        .env("GOALCUP_SERVER", "off")
        .env("PATH", path);
    cmd.arg("setup").args(args).current_dir(home.home());
    common::tty::run(cmd, typed)
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Every path under `dir`: a file's bytes, or None for a folder.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    for path in fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        if path.is_dir() {
            out.extend(snapshot(&path));
        }
        out.insert(path.clone(), fs::read(&path).ok());
    }
    out
}

/// A settings file parsed into JSON values, TOML through serde.
fn parse(file: &Path) -> Value {
    let text = fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    match file.extension().and_then(|x| x.to_str()) {
        Some("toml") => serde_json::to_value(text.parse::<toml::Table>().unwrap()).unwrap(),
        _ => serde_json::from_str(&text).unwrap(),
    }
}

#[test]
fn no_terminal_asks_nothing_opens_nothing_writes_nothing() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let before = snapshot(home.home());
    let (out, all) = setup(&home, &fake.path(), &["--harness", &c.id]);
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(all.contains("goalcup setup"), "{all}");
    assert!(!all.contains("Ready."), "{all}");
    assert_eq!(snapshot(home.home()), before, "{all}");
    assert!(fake.argv().is_empty(), "the harness ran: {:?}", fake.argv());
    assert!(!all.contains("goalcup mcp"), "{all}");
}

#[test]
fn yes_writes_the_settings_only_into_the_isolated_home() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let before = snapshot(home.home());
    let (out, all) = setup(&home, &fake.path(), &["--harness", &c.id, "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{all}");
    assert!(!all.contains(text::PROBLEM), "{all}");
    assert!(!all.contains("goalcup mcp"), "{all}");
    assert_eq!(fake.argv(), ["--version"]);

    let iso = isolated_home(&home.goalcup_home(), &c.id);
    let lock = PathBuf::from(format!("{}.goalcup.lock", iso.display()));
    for (path, now) in snapshot(home.home()) {
        let kept = before.get(&path) == Some(&now);
        let ours = path.starts_with(&iso) || iso.starts_with(&path);
        let ours = ours || path == setup_json(&home.goalcup_home()) || path == lock;
        assert!(kept || ours, "setup wrote {}", path.display());
    }
    for row in c.update_off.iter().chain(&c.no_prompts) {
        let file = PathBuf::from(row.file.replace("{home}", &iso.to_string_lossy()));
        let doc = parse(&file);
        let got = row.key.split('.').try_fold(&doc, |v, k| v.get(k));
        let got = got.map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned));
        assert_eq!(got.as_deref(), Some(row.value.as_str()), "{}", row.key);
    }

    let last_folder = |out: &Output| {
        let stdout = lossy(&out.stdout);
        let quoted = stdout.split('"').skip(1).step_by(2);
        let folders = quoted.filter(|p| Path::new(p).is_dir());
        folders.last().map(PathBuf::from)
    };
    assert_eq!(last_folder(&out), Some(iso.clone()), "{all}");

    // Point 6: with no row writable, setup.json names none and the home is still printed last.
    let files: Vec<PathBuf> = (c.update_off.iter().chain(&c.no_prompts))
        .map(|r| PathBuf::from(r.file.replace("{home}", &iso.to_string_lossy())))
        .collect();
    files.iter().for_each(|f| fs::write(f, "[").unwrap());
    let (out, all) = setup(&home, &fake.path(), &["--harness", &c.id, "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{all}");
    let saved = fs::read(setup_json(&home.goalcup_home())).unwrap();
    let saved: Value = serde_json::from_slice(&saved).expect("setup.json parses");
    assert_eq!(saved["update_off"], Value::Array(vec![]), "{saved}");
    assert_eq!(saved["no_prompts"], Value::Array(vec![]), "{saved}");
    let kept = files.iter().all(|f| fs::read(f).unwrap() == b"[");
    assert!(kept, "a row was written");
    assert_eq!(last_folder(&out), Some(iso), "{all}");
}

#[test]
fn yes_without_the_program_on_path_writes_nothing() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let empty = tempfile::tempdir().unwrap();
    let before = snapshot(home.home());
    let path = empty.path().to_string_lossy().into_owned();
    let (out, all) = setup(&home, &path, &["--harness", &c.id, "--yes"]);
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert_eq!(snapshot(home.home()), before, "{all}");
}

#[test]
fn record_host_refuses_an_address_this_computer_and_a_never_host() {
    let _guard = guard();
    let home = TempHome::new();
    let list = HostList::from_file(builtin::HOSTS.as_bytes(), "hosts").unwrap();
    let raw: toml::Table = builtin::HOSTS.parse().unwrap();
    let names = raw["never"].as_array().unwrap();
    let never = (names.iter())
        .filter_map(|v| v.as_str())
        .filter(|n| !n.contains('*'))
        .find(|n| list.decide(n) == Decision::Never)
        .expect("a never host in the built-in list");
    let file = record_hosts(&home.goalcup_home());
    for bad in ["203.0.113.7", "localhost", never] {
        let (out, all) = setup(&home, "/usr/bin:/bin", &["--record-host", bad]);
        assert_eq!(out.status.code(), Some(1), "{bad}: {all}");
        assert!(!all.contains(bad), "the refusal repeats {bad}: {all}");
        assert!(!file.exists(), "{bad}");
    }
    for _ in 0..2 {
        let args = ["--record-host", "llm.example.com"];
        let (out, all) = setup(&home, "/usr/bin:/bin", &args);
        assert_eq!(out.status.code(), Some(0), "{all}");
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().filter(|l| *l == "llm.example.com").count(), 1);
    }
}

/// Nothing new outside the isolated home, `setup.json` and the home's lock (never `~/.claude`).
fn only_ours(home: &TempHome, c: &Connector, before: &BTreeMap<PathBuf, Option<Vec<u8>>>) {
    let iso = isolated_home(&home.goalcup_home(), &c.id);
    let lock = PathBuf::from(format!("{}.goalcup.lock", iso.display()));
    for (path, now) in snapshot(home.home()) {
        let ours = path.starts_with(&iso) || iso.starts_with(&path) || path == lock;
        let ours = ours || path == setup_json(&home.goalcup_home());
        assert!(
            before.get(&path) == Some(&now) || ours,
            "wrote {}",
            path.display()
        );
    }
}

#[test]
fn a_terminal_takes_the_saved_harness_on_enter_and_opens_it_once() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let (out, all) = setup(&home, &fake.path(), &["--harness", &c.id, "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{all}");
    let (before, probed) = (snapshot(home.home()), fake.argv().len());
    let (code, all) = setup_tty(&home, &fake.path(), &[], "\n\n\n");
    assert_eq!(code, Some(0), "{all}");
    assert_eq!(fake.argv().len(), probed + 2, "{all}");
    assert!(all.contains("Ready."), "{all}");
    only_ours(&home, &c, &before);
}

#[test]
fn answering_n_still_writes_update_off_and_leaves_no_prompts() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let before = snapshot(home.home());
    let (code, all) = setup_tty(&home, &fake.path(), &["--harness", &c.id], "\nn\n");
    assert_eq!(code, Some(0), "{all}");
    assert!(all.contains(&text::no_prompts_left(&c.name)), "{all}");
    only_ours(&home, &c, &before);
    let iso = isolated_home(&home.goalcup_home(), &c.id);
    let value = |row: &connector::SettingRow| {
        let file = PathBuf::from(row.file.replace("{home}", &iso.to_string_lossy()));
        let doc = file.exists().then(|| parse(&file))?;
        let got = row.key.split('.').try_fold(&doc, |v, k| v.get(k))?;
        Some(got.as_str().map_or_else(|| got.to_string(), str::to_owned))
    };
    for row in &c.update_off {
        assert_eq!(
            value(row).as_deref(),
            Some(row.value.as_str()),
            "{}",
            row.key
        );
    }
    for row in &c.no_prompts {
        assert_ne!(
            value(row).as_deref(),
            Some(row.value.as_str()),
            "{}",
            row.key
        );
    }
    let saved = fs::read(setup_json(&home.goalcup_home())).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["no_prompts"], Value::Array(vec![]), "{saved}");
    assert_ne!(saved["update_off"], Value::Array(vec![]), "{saved}");
}

/// "no" typed in full is no, as `n` is: the no-prompt rows are not written.
#[test]
fn answering_no_in_full_leaves_no_prompts() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let (code, all) = setup_tty(&home, &fake.path(), &["--harness", &c.id], "\nNo\n");
    assert_eq!(code, Some(0), "{all}");
    assert!(all.contains(&text::no_prompts_left(&c.name)), "{all}");
    let saved = fs::read(setup_json(&home.goalcup_home())).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["no_prompts"], Value::Array(vec![]), "{saved}");
}

/// An answer that is neither a yes nor a no is asked again, and the end of input is no: only a
/// yes someone gave switches approval prompts off.
#[test]
fn an_unclear_answer_is_asked_again_and_no_answer_is_no() {
    let _guard = guard();
    for typed in ["\nnope\nn\n", "\nq\n\x04", "\n\x04"] {
        let (home, c) = (TempHome::new(), connector());
        let fake = Fake::new(&c.program);
        let (code, all) = setup_tty(&home, &fake.path(), &["--harness", &c.id], typed);
        assert_eq!(code, Some(0), "{typed:?}: {all}");
        let asked = all.matches("[Y/n]").count();
        let again = all.matches(text::ANSWER_Y_OR_N).count();
        assert_eq!(
            (asked, again),
            if typed.len() > 2 { (2, 1) } else { (1, 0) },
            "{typed:?}: {all}"
        );
        assert!(
            all.contains(&text::no_prompts_left(&c.name)),
            "{typed:?}: {all}"
        );
        let saved = fs::read(setup_json(&home.goalcup_home())).unwrap();
        let saved: Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(saved["no_prompts"], Value::Array(vec![]), "{saved}");
    }
}

/// `home.home()/tester.toml`: `id = "tester"`, `name = "Tester"`, `program = "goalcup-tester"`,
/// then `extra`.
fn tester(home: &TempHome, extra: &str) -> PathBuf {
    let file = home.home().join("tester.toml");
    let head = "id = \"tester\"\nname = \"Tester\"\nprogram = \"goalcup-tester\"\n";
    fs::write(&file, format!("{head}{extra}")).unwrap();
    file
}

/// `setup.json` parsed.
fn saved(home: &TempHome) -> Value {
    let bytes = fs::read(setup_json(&home.goalcup_home())).unwrap();
    serde_json::from_slice(&bytes).expect("setup.json parses")
}

/// G34: the yes is kept for a harness whose switch is a launch argument, and a later `n` clears it.
#[test]
fn the_no_prompts_answer_is_kept_for_launch_arguments() {
    let _guard = guard();
    let home = TempHome::new();
    let file = tester(&home, "no_prompts_args = [\"--no-asking\"]\n");
    let (fake, file) = (
        Fake::new("goalcup-tester"),
        file.to_string_lossy().into_owned(),
    );
    let (out, all) = setup(&home, &fake.path(), &["--harness", &file, "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{all}");
    assert_eq!(saved(&home)["prompts_off"], Value::Bool(true), "{all}");
    assert!(all.contains(&text::no_prompts_flag("Tester")), "{all}");
    // The flag is not in the home, so the home line claims no approval setting there.
    let iso = isolated_home(&home.goalcup_home(), "tester");
    assert!(
        all.contains(&text::settings_set("Tester", &iso, false, false)),
        "{all}"
    );
    let (code, all) = setup_tty(&home, &fake.path(), &["--harness", &file], "\nn\n");
    assert_eq!(code, Some(0), "{all}");
    assert_eq!(saved(&home)["prompts_off"], Value::Bool(false), "{all}");
}

/// G34: nothing to switch off asks nothing and claims nothing about approvals.
#[test]
fn nothing_to_switch_off_asks_no_question() {
    let _guard = guard();
    let home = TempHome::new();
    let file = tester(&home, "").to_string_lossy().into_owned();
    let fake = Fake::new("goalcup-tester");
    // Enter for the sign-in open; the `n` would answer the question if one were asked.
    let (code, all) = setup_tty(&home, &fake.path(), &["--harness", &file], "\nn\n");
    assert_eq!(code, Some(0), "{all}");
    assert!(!all.contains(&text::no_prompts_question("Tester")), "{all}");
    assert!(!all.contains(&text::no_prompts_left("Tester")), "{all}");
    assert_eq!(saved(&home)["prompts_off"], Value::Bool(false), "{all}");
}

/// A proxy network is refused in one plain line that names the variable, never its value, and
/// setup writes nothing. An empty variable is no proxy.
#[test]
fn setup_refuses_a_proxy_network() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let args = ["--harness", c.id.as_str(), "--yes"];
    for var in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
        let (out, all) = setup_env(
            &home,
            &fake.path(),
            &args,
            &[(var, "http://u:s3cret@p:8080")],
        );
        assert_eq!(out.status.code(), Some(1), "{all}");
        assert_eq!(
            all.trim(),
            format!(
                "goalcup: Your network sends traffic through a proxy ({var} is set). goalcup does not \
                 support proxy networks yet. Unset it or use another network, then run this again."
            )
        );
        assert!(
            !isolated_home(&home.goalcup_home(), &c.id).exists(),
            "{all}"
        );
    }
    let (out, all) = setup_env(&home, &fake.path(), &args, &[("HTTPS_PROXY", " ")]);
    assert_eq!(out.status.code(), Some(0), "{all}");
}

/// A connector file that does not load is named before a network refusal.
#[test]
fn setup_names_a_bad_connector_before_the_network() {
    let _guard = guard();
    let home = TempHome::new();
    let args = ["--harness", "/nonexistent/x.toml", "--yes"];
    let (out, all) = setup_env(&home, "", &args, &[("HTTPS_PROXY", "http://p:8080")]);
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(
        all.contains("x.toml") && !all.contains("HTTPS_PROXY"),
        "{all}"
    );
}

/// G141: a network that inspects TLS is refused the same way, and setup writes nothing.
#[test]
fn setup_refuses_an_inspected_network() {
    use common::upstream::{Script, Upstream};
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let host = "api.anthropic.com";
    let inspector = Upstream::start(Script::ok(b"").with_tls(&[host], &[common::pki::HTTP11]));
    let to = format!("{host}={}", inspector.addr());
    let args = ["--harness", c.id.as_str(), "--yes"];
    let (out, all) = setup_env(
        &home,
        &fake.path(),
        &args,
        &[("GOALCUP_TEST_UPSTREAM", &to)],
    );
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(all.contains("inspects encrypted traffic"), "{all}");
    assert!(
        !isolated_home(&home.goalcup_home(), &c.id).exists(),
        "{all}"
    );
}

#[test]
fn setup_names_goalcup_when_its_server_is_unreachable() {
    let _guard = guard();
    let (home, c) = (TempHome::new(), connector());
    let fake = Fake::new(&c.program);
    let args = ["--harness", &c.id, "--yes"];
    let envs = [("GOALCUP_SERVER", "http://127.0.0.1:9")];
    let (out, all) = setup_env(&home, &fake.path(), &args, &envs);
    assert_eq!(out.status.code(), Some(0), "{all}");
    let line = all.lines().find(|l| l.contains("its server")).expect(&all);
    assert!(line.starts_with("goalcup "), "{line}");
}
