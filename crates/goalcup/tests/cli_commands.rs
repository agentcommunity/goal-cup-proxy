//! The command tree (PRD-10 section 1 and section 11): the eight commands, the cut ones gone,
//! exit codes never 2, the version, and file connectors refused in a competition run before
//! anything is written. Facts only; no wording.

use std::path::Path;
use std::process::{Command, Output};

const COMMANDS: [&str; 8] = [
    "setup",
    "start",
    "continue",
    "recover",
    "status",
    "seal",
    "upload",
    "time-left",
];

/// A fresh, empty home for one spawn. `GOALCUP_SERVER=off`: unset would mean production.
struct Homes {
    goalcup: tempfile::TempDir,
    user: tempfile::TempDir,
}

impl Homes {
    fn new() -> Homes {
        Homes {
            goalcup: tempfile::tempdir().unwrap(),
            user: tempfile::tempdir().unwrap(),
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_goalcup"))
            .args(args)
            .env("GOALCUP_SERVER", "off")
            .env("GOALCUP_HOME", self.goalcup.path())
            .env("HOME", self.user.path())
            .env("XDG_CONFIG_HOME", self.user.path())
            .env_remove("https_proxy") // a build box's proxy refuses every start
            .env_remove("HTTPS_PROXY")
            .env_remove("all_proxy")
            .env_remove("ALL_PROXY")
            .output()
            .unwrap()
    }
}

fn is_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().next().is_none()
}

/// An error is one line `goalcup: <text>` on stderr.
fn one_error_line(out: &Output) {
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(err.lines().count(), 1, "stderr: {err}");
    assert!(err.starts_with("goalcup: "), "stderr: {err}");
}

#[test]
fn help_lists_exactly_the_eight_commands() {
    let out = Homes::new().run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8(out.stdout).unwrap();
    let names: Vec<&str> = help
        .lines()
        .skip_while(|l| l.trim() != "Commands:")
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    assert_eq!(names, COMMANDS);
}

/// Text names a command that a test of its own will not see cut: (file, command, reason). An
/// entry that no longer excuses a hit fails as stale.
const NAMED_ALLOWED: &[(&str, &str, &str)] = &[(
    "server/worker/src/auth.ts",
    "login",
    "#408 cuts this 401 text",
)];

/// Every code span `` `goalcup <word> [up to three more words]` `` in a text file below `dir`.
fn goalcup_spans(root: &Path, dir: &str, out: &mut Vec<(String, usize, String)>) {
    let path = root.join(dir);
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(&path)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for entry in entries {
            let name = entry.file_name().unwrap().to_string_lossy().into_owned();
            if !["fixtures", "node_modules", "target"].contains(&&*name) && !name.starts_with('.') {
                goalcup_spans(root, &format!("{dir}/{name}"), out);
            }
        }
        return;
    }
    // History names cut commands on purpose; a binary file has no text.
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    if dir == "docs/DECISIONS.md" {
        return;
    }
    for (n, line) in text.lines().enumerate() {
        for (at, _) in line.match_indices("`goalcup ") {
            let Some(len) = line[at + 1..].find('`') else {
                continue;
            };
            let words: Vec<&str> = line[at + 1..at + 1 + len].split(' ').collect();
            let command = words[1];
            if words.len() <= 4
                && words.iter().all(|w| !w.is_empty())
                && command.starts_with(|c: char| c.is_ascii_lowercase())
                && command.chars().all(|c| c.is_ascii_lowercase() || c == '-')
            {
                out.push((dir.to_string(), n + 1, command.to_string()));
            }
        }
    }
}

/// Point 6: text never sends a participant or an agent to a command that does not exist (R19-5).
#[test]
fn every_goalcup_command_named_in_the_text_is_real() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut spans = Vec::new();
    let mut dirs: Vec<String> = [
        "docs",
        "skills",
        "scripts",
        "packaging",
        "connectors",
        "server/worker/src",
    ]
    .map(String::from)
    .to_vec();
    for entry in std::fs::read_dir(&root).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".md") {
            dirs.push(name);
        }
    }
    for entry in std::fs::read_dir(root.join("crates")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        dirs.push(format!("crates/{name}/src"));
    }
    for dir in &dirs {
        goalcup_spans(&root, dir, &mut spans);
    }
    assert!(spans.len() > 100, "too few commands found: {}", spans.len());
    let mut used = vec![false; NAMED_ALLOWED.len()];
    let mut hits = Vec::new();
    for (file, line, command) in &spans {
        if COMMANDS.contains(&&**command) || command == goalcup::cli::RECORDER_SUBCOMMAND {
            continue;
        }
        match NAMED_ALLOWED
            .iter()
            .position(|(f, c, _)| f == file && c == command)
        {
            Some(n) => used[n] = true,
            None => hits.push(format!("{file}:{line}: `goalcup {command}`")),
        }
    }
    assert!(hits.is_empty(), "no such command:\n{}", hits.join("\n"));
    let stale: Vec<_> = NAMED_ALLOWED
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|((file, command, _), _)| format!("{file}: {command}"))
        .collect();
    assert!(
        stale.is_empty(),
        "NAMED_ALLOWED entries that excuse nothing any more:\n{}",
        stale.join("\n")
    );
}

#[test]
fn harness_help_names_the_built_in_ids() {
    let homes = Homes::new();
    for cmd in ["setup", "start"] {
        let out = homes.run(&[cmd, "--help"]);
        let help = String::from_utf8(out.stdout).unwrap();
        for (id, _) in goalcup::connector::builtin::CONNECTORS {
            assert!(help.contains(id), "{cmd} --help lacks {id}: {help}");
        }
    }
}

#[test]
fn internal_flags_are_accepted_but_not_in_the_help() {
    let homes = Homes::new();
    for cmd in ["start", "continue"] {
        let help = String::from_utf8(homes.run(&[cmd, "--help"]).stdout).unwrap();
        for flag in ["--test", "--connector", "--hosts"] {
            assert!(!help.contains(flag), "{cmd} --help shows {flag}: {help}");
        }
    }
}

#[test]
fn a_typo_d_flag_is_one_line_with_the_did_you_mean() {
    let out = Homes::new().run(&["start", "--hrness", "x"]);
    assert_eq!(out.status.code(), Some(1));
    one_error_line(&out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--harness"), "stderr: {err}");
}

#[test]
fn cut_commands_and_unknown_flags_exit_1_never_2() {
    let homes = Homes::new();
    let cases: [&[&str]; 9] = [
        &["login"],
        &["mcp"],
        &["doctor"],
        &["entries"],
        &["prep"],
        &["--bogus"],
        &["status", "--bogus"],
        &["setup", "--json"],
        &["start", "--dev"],
    ];
    for args in cases {
        let out = homes.run(args);
        assert_eq!(out.status.code(), Some(1), "goalcup {args:?}");
        one_error_line(&out);
    }
    assert!(is_empty(homes.goalcup.path()));
}

#[test]
fn version_is_the_workspace_version() {
    // The workspace version (Cargo.toml), so a release bump needs no test edit.
    let out = Homes::new().run(&["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        concat!("goalcup ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn file_flags_in_a_competition_run_are_refused_before_anything_is_written() {
    for flag in ["--connector", "--hosts"] {
        let extras: [&[&str]; 2] = [&[], &["--repo", "someone/somewhere"]];
        for extra in extras {
            let homes = Homes::new();
            // A file that does not exist: refused before anything is read.
            let none = homes.goalcup.path().join("none.toml");
            let mut args = vec!["start", flag, none.to_str().unwrap()];
            args.extend_from_slice(extra);
            let out = homes.run(&args);
            assert_eq!(out.status.code(), Some(1), "goalcup {args:?}");
            one_error_line(&out);
            assert!(is_empty(homes.goalcup.path()), "goalcup {args:?}");
        }
    }
}

#[test]
fn a_connector_file_given_to_harness_is_refused_in_a_competition_run() {
    let homes = Homes::new();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mine.toml");
    std::fs::write(&file, "").unwrap();
    let args = [
        "start",
        "--harness",
        file.to_str().unwrap(),
        "--repo",
        "someone/somewhere",
    ];
    let out = homes.run(&args);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--harness"));
    assert!(is_empty(homes.goalcup.path()));
}

#[test]
fn no_command_prints_the_help_and_exits_1() {
    let out = Homes::new().run(&[]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(COMMANDS.iter().all(|c| err.contains(c)), "stderr: {err}");
}

/// PRD-17 HF4: a second start on a harness home that a run already holds refuses with exit 1
/// before anything is asked of the server (the address is dead: a call would end with 3) and
/// before anything is written.
#[test]
fn second_start_on_one_home_refuses() {
    let homes = Homes::new();
    let project = homes.user.path().join("p");
    std::fs::create_dir_all(&project).unwrap();
    let connector = homes.user.path().join("tester.toml");
    std::fs::write(
        &connector,
        "id = \"tester\"\nname = \"Tester\"\nprogram = \"true\"\nskills_dir = \"{home}/skills\"\n",
    )
    .unwrap();
    let held = homes.goalcup.path().join("homes");
    std::fs::create_dir_all(&held).unwrap();
    let lock = std::fs::File::create(held.join("tester.goalcup.lock")).unwrap();
    lock.try_lock().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_goalcup"))
        .args(["start", "--practice", "--connector"])
        .arg(&connector)
        .current_dir(&project)
        .env("GOALCUP_SERVER", "http://127.0.0.1:1")
        .env("GOALCUP_HOME", homes.goalcup.path())
        .env("HOME", homes.user.path())
        .env("XDG_CONFIG_HOME", homes.user.path())
        .env_remove("https_proxy") // a build box's proxy refuses every start
        .env_remove("HTTPS_PROXY")
        .env_remove("all_proxy")
        .env_remove("ALL_PROXY")
        .env_remove("GOALCUP_TIME_LEFT_FILE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    one_error_line(&out);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(&held.join("tester").display().to_string()),
        "{err}"
    );
    assert!(!homes.goalcup.path().join("runs").exists());
    drop(lock);
}
