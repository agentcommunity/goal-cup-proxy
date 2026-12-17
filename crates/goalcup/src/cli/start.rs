//! `goalcup start` (PRD-10 section 3). [`prepare`] is everything before the hand-over: the
//! refusals and folder checks, the connector and its plan, the approval and the open run, the mask
//! values, the sleep lock, the skill and the launch block. It returns the plan and the start facts
//! (seam S17) for `watchdog::run`. Nothing before the launch times out sooner than the approval
//! code lives (P14): the only timers are `approve`'s. No token or credential is printed.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::to_value;

use super::approve::{self, Ask, Stop};
use super::{
    ConnectorSource, RunMode, Server, awake, fail, finish, folder, log, push, say, skill, text,
};
use crate::connector::{self, Connector, Env, LaunchPlan};
use crate::mask::{Masker, SecretValue, launch_values, skipped_values};
use crate::pipeline::Mono;
use crate::watchdog::{self, CaPem, StartFacts};

/// The start arguments. `repo` is `<owner>/<name>`. `test` makes an organizer test run, `practice`
/// a practice run, neither a competition run (which needs `repo`). `name` only goes on the
/// approval link, for the sign-up form there.
#[derive(Default)]
pub struct Args<'a> {
    pub harness: Option<&'a str>,
    pub practice: bool,
    pub test: bool,
    pub repo: Option<&'a str>,
    pub name: Option<&'a str>,
    pub prompt: Option<&'a Path>,
    pub connector: Option<&'a Path>,
    pub hosts: Option<&'a Path>,
}

/// What `start` reads from the machine, so a test can give its own.
pub struct Ctx {
    pub home: PathBuf,
    pub project: PathBuf,
    pub vars: BTreeMap<String, String>,
    pub server: Server,
    /// GitHub's API address, for the repository and token checks.
    pub github_api: String,
}

/// Everything the hand-over needs. `_lock` keeps the machine awake while this lives.
pub struct Ready {
    pub plan: LaunchPlan,
    pub facts: StartFacts,
    pub _lock: Option<awake::SleepLock>,
}

/// `goalcup start`: the checks, the approval and the open run ([`prepare`]), then the hand-over to
/// the watchdog, which is this process from here (PRD-02 section 8). The end screen follows the
/// watchdog's return; the exit code is the harness's, passed through.
pub fn run(a: &Args) -> ExitCode {
    if (a.connector.is_some() || a.hosts.is_some()) && !(a.practice || a.test) {
        return fail(text::FILE_FLAGS_COMPETE);
    }
    let home = match super::home() {
        Ok(h) => h,
        Err(e) => return fail(e),
    };
    let Ok(project) = std::env::current_dir() else {
        return fail(text::PROJECT_GONE);
    };
    let server = match super::server() {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let ctx = Ctx {
        home,
        project,
        vars: super::env_vars(),
        server,
        github_api: approve::GITHUB_API.to_owned(),
    };
    if let Some(t) = crate::proxy::proxy_network(&ctx.vars) {
        return fail(&t);
    }
    if let Some(t) = crate::proxy::inspected_network() {
        return fail(&t);
    }
    match prepare(a, &ctx, &mut std::io::stdout()) {
        Err(stop) => {
            say(&stop.text);
            ExitCode::from(stop.code)
        }
        Ok(ready) => hand_over(ready),
    }
}

extern "C" fn on_signal(_: libc::c_int) {
    // A Ctrl-C reaches the harness through the terminal; this process stays for the end screen.
}

/// Hands the terminal to the watchdog and, when it returns, the end screen and the upload
/// progress. The ready line and the Ctrl-C handler both wait for the recorder's `status.json`,
/// the step right before it tells the watchdog `ready`. Until then a Ctrl-C kills this process,
/// which is the watchdog; a recorder it already started then runs on alone, and `goalcup status`
/// shows it and `goalcup seal` closes it. A SIGTERM to this process is not turned into a seal:
/// `goalcup seal` is what writes that reason. The ready line is printed by a thread that polls, so
/// the harness may open a few ms before it (seam question to PRD-02: a ready hook in
/// `watchdog::run`, so the print can be ordered before the harness starts).
pub(super) fn hand_over(ready: Ready) -> ExitCode {
    // `_lock` keeps the machine awake until this function returns.
    let Ready { plan, facts, _lock } = ready;
    let (dir, name, run) = (
        facts.entry_dir.clone(),
        plan.connector.name.clone(),
        facts.run.clone(),
    );
    log::line(&dir, "start_handover", &[]);
    let line = text::recording_now(&name);
    let status = super::status_json(&dir);
    let done = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&done);
    let printer = std::thread::spawn(move || {
        while !status.exists() {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let handler = on_signal as *const () as libc::sighandler_t;
        // SAFETY: `signal` with a handler that does nothing.
        unsafe { libc::signal(libc::SIGINT, handler) };
        tell(&line);
    });
    let code = watchdog::run(plan, facts);
    // Joined before the reset, so the thread cannot install the handler after it.
    done.store(true, Ordering::Relaxed);
    let _ = printer.join();
    // SAFETY: back to the default action, so Ctrl-C ends only this wait for the upload.
    unsafe { libc::signal(libc::SIGINT, libc::SIG_DFL) };
    log::line(&dir, "start_returned", &[]);
    // 78 is the recorder's masking refusal only when it never wrote a `status.json`; a harness
    // that itself exits 78 leaves a recorded part.
    let refused =
        code == ExitCode::from(watchdog::MASK_REFUSED) && !super::status_json(&dir).exists();
    let not_started = code == ExitCode::from(watchdog::NOT_STARTED);
    let _ = write!(
        std::io::stdout(),
        "{}",
        finish::closing(&dir, &name, &run, refused, not_started)
    );
    if !refused {
        finish::wrap_up(&dir, &mut tell);
    }
    if refused { ExitCode::from(1) } else { code }
}

/// One line to the terminal. A closed terminal is not an error: the run goes on, so a failed
/// write is dropped (`println!` would panic on it).
fn tell(line: &str) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn stop(text: String) -> Stop {
    Stop { text, code: 1 }
}

/// What the checks before the approval leave: nothing is on disk or on the server yet.
struct Checked {
    mode: RunMode,
    prompt: Option<String>,
    connector: Connector,
    plan: LaunchPlan,
    values: Vec<SecretValue>,
}

/// Steps 1 and 2 and the mask check of step 6 (section 3): load the connector (read only), the
/// folder, then the plan, then masking, all before an approval is spent.
fn check(a: &Args, c: &Ctx) -> Result<Checked, Stop> {
    let mode = match (a.test, a.practice, a.repo) {
        (true, _, _) => RunMode::Test,
        (_, true, _) => RunMode::Practice,
        (_, _, Some(_)) => RunMode::Competition,
        _ => return Err(stop(text::NEEDS_REPO.to_owned())),
    };
    // `load` reads a file for a `/` or `.toml`: in a competition run only built-ins count.
    if mode == RunMode::Competition
        && a.harness
            .is_some_and(|h| h.contains('/') || h.ends_with(".toml"))
    {
        return Err(stop(text::FILE_FLAGS_COMPETE.to_owned()));
    }
    // Step 1: load the connector. `load` only reads, so a refused start has still created nothing.
    let saved = super::saved_harness(&c.home);
    let id = match (a.connector, a.harness.map(str::to_owned).or(saved)) {
        // `load` takes a file when the argument holds a `/` or ends `.toml`.
        (Some(p), _) => Some(match p.to_string_lossy() {
            s if s.contains('/') || s.ends_with(".toml") => s.into_owned(),
            s => format!("./{s}"),
        }),
        (None, id) => id,
    };
    let loaded = match id {
        Some(id) => Some(connector::load(&id, a.hosts).map_err(|e| stop(e.to_string()))?),
        None => None,
    };
    // Step 2: the folder, every problem at once.
    let (prompt, bad_prompt) = match a.prompt.filter(|p| p.exists()).map(push::read_prompt) {
        Some(Ok(p)) => (Some(p), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let mut problems = match folder::check(&c.project, &c.home, a.repo.is_some(), a.prompt) {
        Err(problems) => problems,
        Ok(warnings) => {
            warnings.iter().for_each(|w| say(w));
            Vec::new()
        }
    };
    problems.extend(bad_prompt);
    if !problems.is_empty() {
        let list: String = problems.iter().map(|p| format!("\n  {p}")).collect();
        let (head, none) = (text::FOLDER_REFUSED, text::NOTHING_CREATED);
        return Err(stop(format!("{head}{list}\n{none}")));
    }
    // Step 1, the rest: the plan writes the harness home, so it follows the folder checks. A plan
    // refusal names a file and a key, never a value.
    let Some(connector) = loaded else {
        return Err(stop(text::NO_HARNESS_SAVED.to_owned()));
    };
    if !connector::launch::resolve_program(&connector.program, &c.vars).is_absolute() {
        return Err(stop(text::not_installed(&connector.name)));
    }
    let env = Env {
        vars: c.vars.clone(),
        workspace: c.project.clone(),
        resume: false,
        run_start: SystemTime::now(),
        goalcup_home: c.home.clone(),
        server_host: c.server.host().unwrap_or_default().to_owned(),
    };
    let mut plan = connector::plan(
        &connector,
        &env,
        &super::connector_home(&c.home, &connector),
    );
    if let Some(r) = &plan.refusal {
        return Err(stop(text::refusal(r)));
    }
    // Step 6, before the approval, so a mask refusal never spends one. Only the shapes and rules
    // can refuse; values are counted and capped by `launch_values`, so none are compiled here.
    let values = launch_values(&c.project, &plan.env);
    let Ok(masker) = Masker::new(&plan.mask_rules, Vec::new()) else {
        return Err(stop(text::mask_refused()));
    };
    // The version line is masked here, once: the run-open body, `server.json` and the start
    // event all take it from the plan.
    plan.harness_version = plan.harness_version.map(|v| masker.mask_str(&v));
    Ok(Checked {
        mode,
        prompt,
        connector,
        plan,
        values,
    })
}

/// Everything from the checks to the launch block; `watchdog::run` takes what it returns.
pub fn prepare(a: &Args, c: &Ctx, out: &mut dyn std::io::Write) -> Result<Ready, Stop> {
    let agent = agent_name(a.name)?;
    let Checked {
        mode,
        prompt,
        connector,
        mut plan,
        values,
    } = check(a, c)?;
    // Before the approval, so a token GitHub refuses never spends one. `folder::check` has
    // already found exactly one plain `GH_TOKEN=` line for a run with a repository. A local-only
    // run (`off`) checks neither the repository nor the token.
    if let (RunMode::Competition, Some(repo), Server::Url(_)) = (mode, a.repo, &c.server) {
        let env = std::fs::read_to_string(c.project.join(".env.local")).unwrap_or_default();
        let token = env.lines().find_map(|l| l.strip_prefix("GH_TOKEN="));
        approve::check_token(&c.github_api, repo, token.unwrap_or_default())?;
    }
    let name = connector.name.clone();
    let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let (connector_file, hosts_file) = (a.connector.map(absolute), a.hosts.map(absolute));
    // Steps 3 to 5: the repository, the approval, the open run (a null run for `off`).
    let source = ConnectorSource {
        id: connector.id.clone(),
        name: name.clone(),
        source: connector_file
            .as_ref()
            .map_or("builtin".to_owned(), |p| p.display().to_string()),
    };
    let ask = Ask {
        mode,
        connector: &source,
        connector_sha256: &connector.sha256,
        workspace: &c.project,
        session_id: &session_id(),
        harness_version: plan.harness_version.as_deref(),
        repo: a.repo,
        github_api: &c.github_api,
        hosts_file: hosts_file.as_deref(),
        hosts: &plan.hosts,
        machine: serde_json::json!({
            "os": std::env::consts::OS,
            "cpus": std::thread::available_parallelism().map_or(0, |n| n.get()),
        }),
        name: agent,
    };
    let opened = approve::begin(&c.home, &c.server, &ask, out)?;
    let entry_dir = super::entry_dir(&c.home, &opened.run, &opened.entry);
    let _ = std::fs::create_dir_all(&entry_dir);
    // Steps 7 and 8: the sleep lock, then the skill.
    let (lock, sleep_warning) = awake::take(&c.vars);
    skill::install(
        connector.skills_dir.as_deref(),
        &plan.home,
        &c.project,
        &entry_dir,
    );
    // Step 9: the launch block.
    let (local_wall, deadline) = deadline_ms(opened.deadline);
    let mut lines = vec![text::run_kind(mode).to_owned()];
    lines.extend(plan.effective.first_screen.clone());
    lines.extend(super::add_no_prompts_args(&c.home, &c.project, &mut plan));
    lines.extend(first_message(a, c, prompt.as_deref(), &opened.run)?);
    lines.extend(deadline.map(|ms| text::ends_line(ms / 1000, super::now())));
    lines.push(text::upload_to(c.server.host()));
    // An unread version is said once: its note (recorded) is this line.
    if plan.harness_version.is_none() {
        log::line(&entry_dir, "version_unread", &[]);
        let rules = connector.unread_rules();
        let upload = c.server.host().is_some();
        lines.push(text::version_unread(&name, upload, rules.as_deref()));
    } else {
        lines.extend(plan.version_notes.clone());
    }
    lines.extend(plan.trust_notes.clone());
    lines.push(tier_line(
        &name,
        plan.harness_version.as_deref(),
        &connector.id,
    ));
    for (what, file) in [("Connector", &connector_file), ("Host list", &hosts_file)] {
        lines.extend(file.as_deref().map(|f| text::from_file(what, f)));
    }
    lines.push(text::harness_home(&name, &plan.home));
    lines.extend(text::not_masked(skipped_values(&values) as usize));
    lines.extend(sleep_warning);
    let _ = writeln!(out, "{}", lines.join("\n"));
    let part = Part {
        run: opened.run,
        entry: opened.entry,
        segment: 0,
        entry_dir,
        deadline,
        local_wall,
    };
    let facts = start_facts(&c.project, &c.vars, &mut plan, &values, part);
    Ok(Ready {
        plan,
        facts,
        _lock: lock,
    })
}

/// `--name`, trimmed: 1 to 80 characters and no control character, the rule the approval page
/// holds it to.
fn agent_name(raw: Option<&str>) -> Result<Option<&str>, Stop> {
    let Some(name) = raw.map(str::trim) else {
        return Ok(None);
    };
    let fits =
        (1..=80).contains(&name.chars().count()) && !name.contains(|c: char| c.is_ascii_control());
    fits.then_some(Some(name))
        .ok_or_else(|| stop(text::NAME_RULE.to_owned()))
}

/// The deadline is the server's seconds left on the boot clock, put on the wall clock at the same
/// moment `local_wall` is read, so their difference is exactly the time left. Returns
/// `(local_wall, deadline)` in unix ms.
pub(super) fn deadline_ms(left: Option<Mono>) -> (u64, Option<u64>) {
    let local_wall = wall_ms();
    let deadline = left.map(|m| {
        let left_ms = m.ns().saturating_sub(Mono::now().ns()) / 1_000_000;
        local_wall.saturating_add(left_ms)
    });
    (local_wall, deadline)
}

/// Which part the facts are for (`segment` 0 for `start`, then 1, 2 for each `continue`).
pub(super) struct Part {
    pub run: String,
    pub entry: String,
    pub segment: u32,
    pub entry_dir: PathBuf,
    pub deadline: Option<u64>,
    pub local_wall: u64,
}

/// The variables `start_facts` sets at each start, after the connector's `env`: the time-left file
/// and `TMUX_TMPDIR`. The loader refuses a connector that names one.
pub(crate) const SET_AT_START: [&str; 2] = [super::time_left::FILE_ENV, "TMUX_TMPDIR"];

/// The start facts (seam S17) of `start`, `continue` and recover; adds `GOALCUP_TIME_LEFT_FILE` to
/// the plan's environment (section 10), and sets or removes `TMUX_TMPDIR`.
pub(super) fn start_facts(
    project: &Path,
    vars: &BTreeMap<String, String>,
    plan: &mut LaunchPlan,
    values: &[SecretValue],
    part: Part,
) -> StartFacts {
    // Best effort, like the log: a failed write only leaves status and the end screen silent.
    let _ = std::fs::write(
        super::not_masked_file(&part.entry_dir),
        skipped_values(values).to_string(),
    );
    let [time_left_file, tmux_tmpdir] = SET_AT_START;
    plan.env.insert(
        time_left_file.to_owned(),
        part.entry_dir
            .join("upload.json")
            .to_string_lossy()
            .into_owned(),
    );
    // A tmux the harness starts runs its own server with this environment, never the participant's
    // or an earlier part's (G158): `TMUX` is removed, and `TMUX_TMPDIR` is this part's own folder,
    // short enough for macOS's 104-byte socket path. With no safe folder it is unset, and tmux
    // uses its default socket: the start goes on.
    match tmux_dir(Path::new("/tmp"), &part.entry) {
        Some(dir) => plan
            .env
            .insert(tmux_tmpdir.to_owned(), dir.to_string_lossy().into_owned()),
        None => plan.env.remove(tmux_tmpdir),
    };
    StartFacts {
        run: part.run,
        entry: part.entry,
        segment: part.segment,
        entry_dir: part.entry_dir,
        deadline: part.deadline,
        local_wall: part.local_wall,
        workspace: project.to_path_buf(),
        // Each of these five becomes the typed field of the same name (S17) with one edit.
        connector: to_value(&plan.connector).unwrap_or_default(),
        harness_version: plan.harness_version.clone(),
        version_row: plan.version_row.clone(),
        keep: vars.get("GOALCUP_KEEP_PARTS").is_some_and(|v| v == "1"),
        hosts: to_value(&plan.hosts).unwrap_or_default(),
        hosts_sha256: plan.hosts.sha256().to_owned(),
        native: to_value(&plan.native).unwrap_or_default(),
        mask_rules: to_value(&plan.mask_rules).unwrap_or_default(),
        values: to_value(values).unwrap_or_default(),
        // The watchdog mints the run CA and fills this in.
        ca: CaPem {
            cert: String::new(),
            key: String::new(),
        },
        prev: None,
        harness: None,
        null_since: None,
        notes: plan.notes.clone(),
    }
}

/// `<base>/goalcup-<entry>` with mode 0700: made now, or already this user's with that mode (a
/// recover sets up the same part again). `None` when it cannot be made, or is a link, a file,
/// another user's or open to others.
fn tmux_dir(base: &Path, entry: &str) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let dir = base.join(format!("goalcup-{entry}"));
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
    let m = std::fs::symlink_metadata(&dir).ok()?;
    // SAFETY: `geteuid` takes nothing and cannot fail.
    let me = unsafe { libc::geteuid() };
    (m.is_dir() && m.uid() == me && m.mode() & 0o777 == 0o700).then_some(dir)
}

/// Section 8: the push block and the prompt, written to `first-message.txt` and put on the
/// clipboard; the lines the launch block shows for them.
fn first_message(a: &Args, c: &Ctx, prompt: Option<&str>, run: &str) -> Result<Vec<String>, Stop> {
    let Some(prompt) = prompt else {
        return Ok(a
            .repo
            .map(|repo| push_only(repo, &c.project, &c.vars))
            .unwrap_or_default());
    };
    let block = a.repo.map(|repo| push_block(repo, &c.project));
    let dir = super::run_dir(&c.home, run);
    let file = dir.join("first-message.txt");
    let message = push::write_first_message(&dir, block.as_deref(), prompt)
        .map_err(|e| Stop { text: e, code: 3 })?;
    let copied = push::clipboard::copy(&message, &c.vars);
    Ok(vec![text::first_message(&file, copied)])
}

fn push_block(repo: &str, project: &Path) -> Vec<String> {
    let token = project.join(".env.local");
    let url = format!("https://github.com/{repo}");
    push::block(
        &url,
        "Goal Cup",
        text::SUPPORT_ADDRESS,
        ".env.local",
        &token,
    )
}

/// The push lines alone, with no prompt: put on the clipboard, and the lines the launch block
/// shows for them.
pub(super) fn push_only(
    repo: &str,
    project: &Path,
    vars: &BTreeMap<String, String>,
) -> Vec<String> {
    let block = push_block(repo, project);
    push::clipboard::copy(&block.join("\n"), vars);
    let mut lines = vec![text::PUSH_FRAME.to_owned()];
    lines.extend(block.iter().map(|l| format!("  {l}")));
    lines
}

/// One row of `tiers.toml`; the file also holds a reason, which is not shown.
#[derive(serde::Deserialize, Default)]
struct Row {
    tier: String,
    version: String,
    /// Where it was verified, as the pad's `os_id` (`darwin-arm64`); absent or `""` is unknown.
    #[serde(default)]
    os: String,
    /// The verified builds, newest first; with none, a non-empty `(version, os)` is the one build.
    #[serde(default)]
    builds: Vec<Build>,
}

/// One verified `[[<id>.builds]]` entry.
#[derive(serde::Deserialize)]
struct Build {
    version: String,
    #[serde(default)]
    os: String,
}

/// Section 6: the tier line of the connector, from `tiers.toml`.
fn tier_line(name: &str, probed: Option<&str>, id: &str) -> String {
    let mut rows: BTreeMap<String, Row> = toml::from_str(connector::TIERS).unwrap_or_default();
    let row = rows.remove(id).unwrap_or_default();
    let text = |v: &str| connector::version::parse(v).map_or(v.to_owned(), |p| p.text);
    let mut builds: Vec<(String, String)> = (row.builds.iter())
        .filter(|b| !b.version.is_empty())
        .map(|b| (text(&b.version), b.os.clone()))
        .collect();
    if builds.is_empty() && !row.version.is_empty() {
        builds.push((text(&row.version), row.os));
    }
    let version = probed.and_then(connector::version::parse).map(|v| v.text);
    let os = std::env::consts::OS;
    text::tier_line(name, version.as_deref(), &row.tier, &builds, os)
}

pub(super) fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The run's idempotency key for the open: not secret.
pub(super) fn session_id() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("s{:x}{:x}", t.as_nanos(), std::process::id())
}

#[cfg(test)]
mod tests {
    /// The name is trimmed first, then counted in characters, not bytes, as the approval page
    /// counts it; a control character inside it is refused.
    #[test]
    fn the_agent_name_is_trimmed_and_counted_in_characters() {
        let name = |s: &str| super::agent_name(Some(s)).ok().flatten().map(str::to_owned);
        assert_eq!(name("  Night Owl\t"), Some("Night Owl".to_owned()));
        let eighty = "é".repeat(80);
        assert_eq!(name(&format!(" {eighty} ")), Some(eighty.clone()));
        for bad in ["", "   ", &format!("{eighty}é"), "a\u{7f}b", "a\nb", "a\0"] {
            assert!(super::agent_name(Some(bad)).is_err(), "{bad:?}");
        }
        assert!(super::agent_name(None).is_ok_and(|n| n.is_none()));
    }

    /// The part's tmux folder is made private and kept when a recover asks again, and is never a
    /// link, a file, a folder others can open or one that cannot be made.
    #[test]
    fn the_tmux_folder_is_private_or_none() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let base = t.path();
        let made = super::tmux_dir(base, "e1").unwrap();
        let mode = std::fs::metadata(&made).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert_eq!(super::tmux_dir(base, "e1").as_ref(), Some(&made));
        std::os::unix::fs::symlink(&made, base.join("goalcup-e2")).unwrap();
        std::fs::create_dir(base.join("goalcup-e3")).unwrap();
        let open = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(base.join("goalcup-e3"), open).unwrap();
        std::fs::write(base.join("goalcup-e4"), "").unwrap();
        for entry in ["e2", "e3", "e4"] {
            assert_eq!(super::tmux_dir(base, entry), None, "{entry}");
        }
        assert_eq!(super::tmux_dir(&base.join("none"), "e5"), None);
    }

    /// A tiers file that stops parsing would turn every agent into "not verified" without a word.
    #[test]
    fn tiers_file_parses() {
        type Rows = std::collections::BTreeMap<String, super::Row>;
        let rows = toml::from_str::<Rows>(crate::connector::TIERS);
        assert!(rows.is_ok_and(|r| !r.is_empty()));
        let with = "[x]\ntier = \"verified\"\nversion = \"\"\n[[x.builds]]\nversion = \"1.0.0\"\nos = \"linux-x86_64\"\n";
        let rows = toml::from_str::<Rows>(with).unwrap();
        assert_eq!(rows["x"].builds[0].version, "1.0.0");
    }

    // Harness names are stand-ins: rule_code bans real ones in core code.
    #[test]
    fn tier_line_reads_v_prefix_and_trailing_dot() {
        let line = super::tier_line(
            "Fakev",
            Some("Fakev Agent v0.22.6 (2026.9.24)"),
            "fakev-cli",
        );
        assert!(line.starts_with("Fakev 0.22.6: "), "{line}");
        let line = super::tier_line("Fakec", Some("Fakec CLI 1.0.105."), "fakec-cli");
        assert!(line.starts_with("Fakec 1.0.105: "), "{line}");
    }

    #[test]
    fn tier_line_says_build_and_os() {
        use crate::cli::text::tier_line;
        let b: Vec<(String, String)> = [
            ("0.22.6", "darwin-arm64"),
            ("0.22.5", "darwin-arm64"),
            ("0.22.5", "linux-x86_64"),
        ]
        .map(|(v, os)| (v.to_owned(), os.to_owned()))
        .into();
        let row = |v, b: &[_], host| tier_line("Fakev", v, "verified", b, host);
        assert_eq!(
            row(Some("0.22.5"), &b, "macos"),
            "Fakev 0.22.5: verified with goalcup on 0.22.5 (macOS)."
        );
        assert_eq!(
            row(Some("0.22.7"), &b, "macos"),
            "Fakev 0.22.7: not verified on 0.22.7; verified with goalcup on 0.22.6, 0.22.5 (macOS). goalcup records it the same way; goalcup status says if model requests are missing."
        );
        assert_eq!(
            row(Some("0.22.6"), &b, "linux"),
            "Fakev 0.22.6: not verified on 0.22.6; verified with goalcup on 0.22.5 (Linux). goalcup records it the same way; goalcup status says if model requests are missing."
        );
        assert_eq!(
            row(Some("0.22.6"), &b[..2], "linux"),
            "Fakev 0.22.6: verified with goalcup on 0.22.6 (macOS), not on Linux. goalcup records it the same way; goalcup status says if model requests are missing."
        );
        assert_eq!(
            row(None, &b, "macos"),
            "Fakev: verified with goalcup on 0.22.6, 0.22.5 (macOS); goalcup cannot say the build here is one of those."
        );
        let mac = [
            ("0.22.6".to_owned(), "darwin-arm64".to_owned()),
            ("0.22.6".to_owned(), "darwin-x86_64".to_owned()),
        ];
        assert_eq!(
            row(None, &mac, "linux"),
            "Fakev: verified with goalcup on 0.22.6 (macOS), not on Linux; goalcup cannot say the build here is one of those."
        );
        let one = [("2.1.312".to_owned(), String::new())];
        assert_eq!(
            tier_line("Fake Code", Some("2.1.312"), "verified", &one, "linux"),
            "Fake Code 2.1.312: verified with goalcup on 2.1.312."
        );
        assert_eq!(
            tier_line("Fakev", Some("0.22.6"), "not verified", &[], "linux"),
            "Fakev 0.22.6: not verified. goalcup records what reaches it; goalcup status says if model requests are missing."
        );
        assert_eq!(
            tier_line("Fakev", None, "not supported", &[], "linux"),
            "Fakev: not supported. goalcup records its session files and the connections it can see, not its model calls."
        );
    }
}
