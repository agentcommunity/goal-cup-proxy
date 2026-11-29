//! The participant commands (PRD-10): environment, home, the run and entry paths (section 2), pid liveness and the run and part lookup (section 4).

pub mod approve;
pub mod awake;
pub mod continue_run;
pub mod finish;
pub mod folder;
pub mod log;
pub mod notes;
pub mod push;
pub mod recover;
pub mod seal;
pub mod setup;
pub mod skill;
pub mod start;
pub mod status;
pub mod text;
pub mod time_left;
pub mod upload;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::connector::LaunchPlan;
use crate::connector::launch::fill;

/// The hidden subcommand PRD-02's watchdog spawns as `goalcup recorder [--null]`; `main.rs`
/// parses with these two names, so the spawn and the parser cannot drift.
pub const RECORDER_SUBCOMMAND: &str = "recorder";
/// The recorder's null-mode flag, `goalcup recorder --null` (PRD-02 watchdog, null mode).
pub const NULL_FLAG: &str = "--null";

/// The server a run talks to, from `GOALCUP_SERVER`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Server {
    /// The base address, without a trailing `/`.
    Url(String),
    /// `GOALCUP_SERVER=off`: a local-only run, nothing uploaded, parts kept.
    Off,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

/// Where runs live: `GOALCUP_HOME` (taken against the current folder), else `~/Library/Application
/// Support/goalcup` on macOS, else `$XDG_CONFIG_HOME/goalcup` or `~/.config/goalcup`, a relative
/// `HOME` or `XDG_CONFIG_HOME` ignored. Never relative: runs and the credential stay out of the
/// project folder, which is pushed to a public repository (point 4).
pub fn home() -> Result<PathBuf, &'static str> {
    pick_home(
        var("GOALCUP_HOME"),
        var("HOME"),
        var("XDG_CONFIG_HOME"),
        cfg!(target_os = "macos"),
    )
}

fn pick_home(
    goalcup: Option<String>,
    user: Option<String>,
    xdg: Option<String>,
    macos: bool,
) -> Result<PathBuf, &'static str> {
    if let Some(h) = goalcup {
        return std::path::absolute(h).map_err(|_| text::NO_CWD);
    }
    let full = |v: Option<String>| v.map(PathBuf::from).filter(|p| p.is_absolute());
    let user = full(user);
    let found = match (macos, full(xdg), user) {
        (true, _, Some(u)) => Some(u.join("Library/Application Support/goalcup")),
        (false, Some(x), _) => Some(x.join("goalcup")),
        (false, None, Some(u)) => Some(u.join(".config/goalcup")),
        _ => None,
    };
    found.ok_or(text::NO_HOME)
}

/// `GOALCUP_SERVER`: unset is production, `off` a local-only run, `https://` any host, `http://`
/// only a loopback host; a user part (`user@`) is refused, so no credential rides in it.
pub fn server() -> Result<Server, &'static str> {
    parse_server(var("GOALCUP_SERVER").as_deref())
}

fn parse_server(raw: Option<&str>) -> Result<Server, &'static str> {
    let Some(raw) = raw else {
        return Ok(Server::Url("https://ingest.agentcommunity.org".to_owned()));
    };
    if raw == "off" {
        return Ok(Server::Off);
    }
    let Some((authority, https)) = authority(raw) else {
        return Err(text::BAD_SERVER);
    };
    if authority.is_empty() || authority.contains('@') || raw.contains(char::is_whitespace) {
        return Err(text::BAD_SERVER);
    }
    let server = Server::Url(raw.trim_end_matches('/').to_owned());
    if !https && !matches!(server.host(), Some("127.0.0.1" | "::1" | "localhost")) {
        return Err(text::BAD_SERVER);
    }
    Ok(server)
}

/// The authority of an `https://` or `http://` address, and whether it is `https`.
fn authority(url: &str) -> Option<(&str, bool)> {
    let (rest, https) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(r), _) => (r, true),
        (None, Some(r)) => (r, false),
        _ => return None,
    };
    Some((rest.split(['/', '?', '#']).next().unwrap_or(""), https))
}

impl Server {
    /// The host of `Url`, an IPv6 address without its brackets: `never` in every plan (S3).
    pub fn host(&self) -> Option<&str> {
        let Server::Url(url) = self else {
            return None;
        };
        let authority = authority(url)?.0;
        Some(match authority.strip_prefix('[') {
            Some(v6) => v6.split(']').next().unwrap_or(""),
            None => authority.split(':').next().unwrap_or(""),
        })
    }
}

/// `$GOALCUP_HOME/runs/<run>/`.
pub fn run_dir(home: &Path, run: &str) -> PathBuf {
    home.join("runs").join(run)
}

/// `$GOALCUP_HOME/runs/<run>/<entry>/` (PRD-01 section 1).
pub fn entry_dir(home: &Path, run: &str, entry: &str) -> PathBuf {
    run_dir(home, run).join(entry)
}

/// `$GOALCUP_HOME/setup.json`: the saved harness and the values setup wrote.
pub fn setup_json(home: &Path) -> PathBuf {
    home.join("setup.json")
}

/// `$GOALCUP_HOME/record-hosts.txt`: hosts the participant registered, one per line.
pub fn record_hosts(home: &Path) -> PathBuf {
    home.join("record-hosts.txt")
}

/// `$GOALCUP_HOME/homes/<id>`: the harness's isolated home (PRD-11 section 3).
pub fn isolated_home(home: &Path, id: &str) -> PathBuf {
    home.join("homes").join(id)
}

/// The isolated home a new start or setup uses for `c`: its own, else an existing one under an
/// old id, so a home made under that id keeps its sign-in.
pub fn connector_home(home: &Path, c: &crate::connector::Connector) -> PathBuf {
    let own = isolated_home(home, &c.id);
    let old = c.old_ids.iter().map(|id| isolated_home(home, id));
    match own.exists() {
        true => own,
        false => old.into_iter().find(|p| p.exists()).unwrap_or(own),
    }
}

/// The isolated home of a run recorded under `recorded`: that id's home when it is an old id of
/// `c`, as the run's harness used it, else `c`'s own.
pub fn run_home(home: &Path, c: &crate::connector::Connector, recorded: &str) -> PathBuf {
    let old = c.old_ids.iter().any(|id| id == recorded);
    isolated_home(home, if old { recorded } else { &c.id })
}

/// `runs/<run>/server.json`: never holds the credential.
pub fn server_json(run_dir: &Path) -> PathBuf {
    run_dir.join("server.json")
}

/// `runs/<run>/credential`: the run credential, mode 0600.
pub fn credential(run_dir: &Path) -> PathBuf {
    run_dir.join("credential")
}

/// `runs/<run>/<entry>/goalcup.log`, written only through [`log::line`].
pub fn goalcup_log(entry_dir: &Path) -> PathBuf {
    entry_dir.join("goalcup.log")
}

/// `runs/<run>/<entry>/not-masked`: how many key values the start could not add to masking, one
/// number, so `status` and the end screen can say it without the start event.
pub fn not_masked_file(entry_dir: &Path) -> PathBuf {
    entry_dir.join("not-masked")
}

/// The number in [`not_masked_file`]; 0 when the file is missing or unreadable.
pub fn not_masked_count(entry_dir: &Path) -> usize {
    std::fs::read_to_string(not_masked_file(entry_dir))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// `runs/<run>/<entry>/status.json` (PRD-02 section 6, seam S4).
pub fn status_json(entry_dir: &Path) -> PathBuf {
    entry_dir.join("status.json")
}

/// One line `goalcup: <text>` on stderr. A closed stderr is not worth a panic.
pub fn say(text: &str) {
    let _ = writeln!(std::io::stderr(), "goalcup: {text}");
}

/// [`say`], then exit code 1.
pub fn fail(text: &str) -> ExitCode {
    say(text);
    ExitCode::from(1)
}

/// [`say`], then exit code 3: goalcup could not do its job.
pub fn broke(text: &str) -> ExitCode {
    say(text);
    ExitCode::from(3)
}

/// `runs/<run>/server.json` (section 2), written by `start`. It never holds the credential, so
/// `status --json` prints it whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerJson {
    pub v: u32,
    /// The server address; null for `GOALCUP_SERVER=off`.
    pub server: Option<String>,
    /// `r` and 16 hex.
    pub run: String,
    pub mode: RunMode,
    /// RFC 3339 UTC; null when no server set one.
    pub deadline: Option<String>,
    /// `<owner>/<name>`; null for a practice run (what the participant named, not what the server was sent).
    pub repo: Option<String>,
    pub connector: ConnectorSource,
    /// The `--hosts` file, when one was given.
    pub hosts_file: Option<PathBuf>,
    /// The run's parts in the order they started.
    pub entries: Vec<EntryFacts>,
    /// The last continue call this run sent, saved before it was sent. While its part is still the
    /// last, the next continue sends the same `session_id`, so a lost reply gets the same part
    /// back. None in a file an older goalcup wrote.
    #[serde(default)]
    pub last_continue: Option<ContinueCall>,
}

/// A continue call as sent: the part it continued from and the id that makes it repeatable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContinueCall {
    pub previous_entry_id: String,
    pub session_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunMode {
    Practice,
    Test,
    Competition,
}

/// The connector a run uses: `source` is `builtin` or the `--connector` file path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorSource {
    pub id: String,
    /// The harness name shown to the participant.
    pub name: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryFacts {
    /// `e` and 16 hex.
    pub id: String,
    pub harness_version: Option<String>,
    /// Whether `continue` resumed the harness's session.
    pub resumed: bool,
    /// The folder the part ran in (not secret). `goalcup recover` reads the workspace's mask
    /// values from it. None in a file an older goalcup wrote.
    #[serde(default)]
    pub workspace: Option<PathBuf>,
    /// The host lists the part started with (not secret), so a recovered recorder records the
    /// same hosts. None in a file an older goalcup wrote.
    #[serde(default)]
    pub hosts: Option<crate::connector::HostList>,
    /// The part's segment as the first boot used it, so a recovered recorder uses the same one.
    /// None in a file an older goalcup wrote.
    #[serde(default)]
    pub segment: Option<u32>,
}

/// A JSON file read into `T`; None when it is missing or does not parse.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// The harness id saved in `setup.json`; None when there is none.
pub fn saved_harness(home: &Path) -> Option<String> {
    let v = read_json::<serde_json::Value>(&setup_json(home))?;
    Some(v.get("harness")?.as_str()?.to_owned())
}

/// Appends `plan.effective.no_prompts_args`, templates filled, to `plan.argv` when `setup.json`
/// names `plan.connector.id` and holds `prompts_off: true` (D86). Records whether the flag was added
/// and returns the corresponding start screen line.
fn add_no_prompts_args(home: &Path, workspace: &Path, plan: &mut LaunchPlan) -> Option<String> {
    let args = &plan.effective.no_prompts_args;
    if args.is_empty() {
        return None;
    }
    let v = read_json::<serde_json::Value>(&setup_json(home));
    let yes = v.is_some_and(|v| {
        v.get("harness").and_then(|h| h.as_str()) == Some(plan.connector.id.as_str())
            && v.get("prompts_off") == Some(&serde_json::Value::Bool(true))
    });
    plan.notes.push(serde_json::json!({
        "ev": "note", "what": "no_prompts_args", "added": yes,
    }));
    if !yes {
        return Some(text::no_prompts_left(&plan.effective.name));
    }
    let filled = args.iter().map(|a| fill(a, &plan.home, workspace));
    plan.argv.extend(filled);
    Some(text::no_prompts_flag(&plan.effective.name))
}

/// This process's environment, the values that are valid text.
pub fn env_vars() -> std::collections::BTreeMap<String, String> {
    std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect()
}

/// A run and one of its parts, as `goalcup status [PART]` picks them.
#[derive(Clone, Debug)]
pub struct Found {
    pub run: String,
    pub run_dir: PathBuf,
    pub server: Option<ServerJson>,
    /// Every part of the run, oldest first.
    pub entries: Vec<String>,
    /// The part shown: the one named, or the newest.
    pub entry: String,
}

impl Found {
    pub fn entry_dir(&self) -> PathBuf {
        self.run_dir.join(&self.entry)
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// The folders in `dir` whose name starts with `first`, oldest first by `when`.
fn dirs(dir: &Path, first: char, when: impl Fn(&Path) -> Option<SystemTime>) -> Vec<PathBuf> {
    let mut found: Vec<(Option<SystemTime>, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(first))
        })
        .map(|p| (when(&p), p))
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

/// The run folders, oldest first by `server.json` time, else the folder's.
fn runs(home: &Path) -> Vec<PathBuf> {
    let when = |p: &Path| mtime(&server_json(p)).or_else(|| mtime(p));
    dirs(&home.join("runs"), 'r', when)
}

/// The run and part for `goalcup status [PART]`: no argument is the newest run (by `server.json`
/// time, else the folder's) and its newest part; `r…` is that run; `e…` is that part in whichever
/// run holds it. None when there is no such run or it has no part yet.
pub fn find(home: &Path, arg: Option<&str>) -> Option<Found> {
    let runs = runs(home);
    let (run_dir, entry) = match arg {
        None => (runs.last()?.clone(), None),
        Some(a) if a.starts_with('r') => (runs.into_iter().find(|p| p.ends_with(a))?, None),
        Some(a) => (
            runs.into_iter().find(|p| p.join(a).is_dir())?,
            Some(a.to_owned()),
        ),
    };
    let server: Option<ServerJson> = read_json(&server_json(&run_dir));
    let mut entries: Vec<String> = match &server {
        Some(s) if !s.entries.is_empty() => s.entries.iter().map(|e| e.id.clone()).collect(),
        _ => dirs(&run_dir, 'e', mtime)
            .iter()
            .filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
            .collect(),
    };
    if let Some(e) = entry.as_ref().filter(|e| !entries.contains(e)) {
        entries.push(e.clone());
    }
    let entry = entry.or_else(|| entries.last().cloned())?;
    let run = run_dir.file_name()?.to_string_lossy().into_owned();
    Some(Found {
        run,
        run_dir,
        server,
        entries,
        entry,
    })
}

/// Now, in whole seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A UTC time as goalcup writes it (`2026-11-07T10:00:01Z`, a fraction allowed) in whole seconds
/// since 1970. None when it does not parse.
pub fn unix_of(t: &str) -> Option<u64> {
    let b = t.as_bytes();
    let num = |at: usize, len: usize| -> Option<i64> {
        let s = t.get(at..at + len)?;
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    let seps = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    let frac = t.get(19..)?.strip_prefix('.').unwrap_or(t.get(19..)?);
    if !seps.iter().all(|(i, c)| b.get(*i) == Some(c))
        || frac.strip_suffix('Z')?.bytes().any(|b| !b.is_ascii_digit())
    {
        return None;
    }
    let (y, mo, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (h, mi, s) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    // Days since 1970-01-01 from the civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + s).ok()
}

/// This computer's offset from UTC at `unix` in seconds east, and the zone's short name.
pub fn local_offset(unix: u64) -> Option<(i64, String)> {
    unsafe extern "C" {
        fn tzset();
    }
    let t: libc::time_t = unix.try_into().ok()?;
    // SAFETY: `tm` is plain data, valid when all zero.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `tzset` takes no arguments and sets libc's own zone state. `localtime_r` writes only
    // into `tm`, which outlives the call.
    let done = unsafe {
        tzset();
        libc::localtime_r(&t, &mut tm)
    };
    if done.is_null() {
        return None;
    }
    // SAFETY: a non-null `tm_zone` from `localtime_r` points at a NUL-terminated name in libc's
    // static zone table, which lives as long as the process.
    let zone = (!tm.tm_zone.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(tm.tm_zone) });
    let zone = zone.map_or_else(String::new, |z| z.to_string_lossy().into_owned());
    #[allow(clippy::useless_conversion)] // `c_long` is 32 bits on some targets.
    let offset = i64::from(tm.tm_gmtoff);
    Some((offset, zone))
}

// Pid liveness (section 4): `kill(pid, 0)` answers and the OS start time is the one written
// down, so a reused pid is never taken for its writer. The program file is not checked: PRD-02
// makes the recorder and watchdog not dumpable, and the start id already names the process.

/// The OS start time of `pid` as PRD-02 writes `start_id`: on Linux field 22 of `/proc/<pid>/stat`
/// (clock ticks after boot), on macOS the BSD start time in microseconds. None when it is gone.
#[cfg(target_os = "linux")]
pub fn proc_start_id(pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name in brackets may hold spaces and `)`; the fields after the last `)` start at 3.
    stat[stat.rfind(')')? + 1..]
        .split_whitespace()
        .nth(22 - 3)?
        .parse()
        .ok()
}

#[cfg(target_os = "macos")]
pub fn proc_start_id(pid: u32) -> Option<u64> {
    let pid = libc::c_int::try_from(pid).ok()?;
    // SAFETY: `proc_bsdinfo` is plain data, valid when all zero.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: the buffer is `info`, of exactly `size` bytes, and outlives the call.
    let n =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    (n == size).then(|| info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
}

/// The process written down as `pid` with `start_id` still runs: the recorder, the watchdog or
/// the harness.
pub fn alive(pid: u32, start_id: u64) -> bool {
    // `kill(0, 0)` and negative pids address process groups: never ask for those.
    let Ok(p) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 sends nothing; it only checks that the pid exists and may be signalled.
    p > 0 && unsafe { libc::kill(p, 0) } == 0 && proc_start_id(pid) == Some(start_id)
}

/// `rec/watchdog.pid`: one line `<pid> <start_id>`, written by PRD-02's watchdog (seam S8).
pub fn watchdog_pid(entry_dir: &Path) -> Option<(u32, u64)> {
    let text = fs::read_to_string(entry_dir.join("rec").join("watchdog.pid")).ok()?;
    let mut it = text.split_whitespace();
    let pid = it.next()?.parse().ok()?;
    let start_id = it.next()?.parse().ok()?;
    it.next().is_none().then_some((pid, start_id))
}

/// The watchdog of `entry_dir` lives. A missing or odd `rec/watchdog.pid` means no.
pub fn watchdog_alive(entry_dir: &Path) -> bool {
    watchdog_pid(entry_dir).is_some_and(|(pid, start_id)| alive(pid, start_id))
}

#[cfg(test)]
mod tests {
    use super::{parse_server, pick_home};

    /// Point 4: runs and the credential never land in a folder relative to the project.
    #[test]
    fn home_is_never_relative() {
        let s = |v: &str| Some(v.to_owned());
        for macos in [false, true] {
            assert!(pick_home(None, None, None, macos).is_err());
            assert!(pick_home(None, s("rel"), s("rel/x"), macos).is_err());
            let home = pick_home(None, s("/u"), s("rel"), macos).unwrap();
            assert!(home.starts_with("/u"), "{home:?}");
            assert!(
                pick_home(s("rel"), None, None, macos)
                    .unwrap()
                    .is_absolute()
            );
        }
    }

    /// Point 4: no credential in the address, and none sent in the clear off this computer.
    #[test]
    fn server_refuses_a_user_part_and_remote_http() {
        for bad in [
            "http://s.example",
            "http://127.0.0.1@s.example",
            "https://user:pw@s.example",
        ] {
            assert!(parse_server(Some(bad)).is_err(), "{bad}");
        }
        // goalcup's own server is the plan's `never` host, IPv6 included.
        let v6 = parse_server(Some("http://[::1]:8787/")).unwrap();
        assert_eq!(v6.host(), Some("::1"));
    }
}
