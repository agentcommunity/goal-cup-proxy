//! Every message the participant sees (PRD-10 section 13), as plain functions of facts; a harness
//! name comes from the connector, as `name`. The contract words the pad and scripts read stay byte
//! for byte: [`READY_MARK`], [`PROBLEM`] and the `shows the code <code>.` of [`approval_code`].

use std::path::Path;

use serde_json::Value;

use super::RunMode;
use super::status::State;
use crate::connector::Refusal;
use crate::upload::client::ServerError;
use crate::upload::manual::Outcome;
use crate::upload::policy::Class;
use crate::upload::state::{Final, State as Upload, UploadJson};
use crate::watchdog::Exit;

pub const READY_MARK: &str = "Recording in chat mode";

pub const PROBLEM: &str = "PROBLEM:";

pub const SUPPORT_ADDRESS: &str = "goalcup@agentcommunity.org";

pub fn approval_code(code: &str) -> String {
    format!("Check that the approval page shows the code {code}.")
}

pub fn after_help() -> String {
    format!(
        "\
Steps:
  1. goalcup setup                                   once, until it says Ready.
  2. goalcup start --practice                         a 10-minute try, no GitHub (optional)
  3. goalcup start --repo <you>/<repo> --prompt FILE  your run, in the start window; FILE outside the folder
While it runs: goalcup status (in another terminal). If status says so: goalcup recover.
If the agent stopped early: goalcup continue.
Guide: https://github.com/agentcommunity/goal-cup-proxy/blob/main/docs/PARTICIPANT-GUIDE.md
Help: {SUPPORT_ADDRESS}
Exit codes: 0 done; 1 refused, and you can fix it; 3 the command could not do its job."
    )
}

pub const FILE_FLAGS_COMPETE: &str = "--connector, --hosts and a connector file given to --harness \
are for practice and test runs. A competition run uses the connectors built into goalcup.";

pub const BAD_SERVER: &str = "GOALCUP_SERVER must be off, an https:// address, or an http:// \
address on this computer (127.0.0.1, ::1 or localhost).";

pub const NO_HOME: &str = "goalcup cannot tell where to keep your runs: HOME is not set to a full \
path. Set HOME, or GOALCUP_HOME, to a folder outside your project.";

pub const NO_CWD: &str = "goalcup cannot tell where to keep your runs: GOALCUP_HOME is not a full \
path and the current folder cannot be read. Set GOALCUP_HOME to a full path outside your project.";

// Folder checks of `goalcup start` (section 3 step 2): the lead line, a line per problem, then `NOTHING_CREATED`.
pub const FOLDER_REFUSED: &str = "this folder cannot hold a run yet. Fix each of these, then run \
the command again:";

pub const NOTHING_CREATED: &str = "Nothing was created.";

pub const PROJECT_GONE: &str = "the project folder is gone: the folder this was run in cannot be \
read any more. Change to your project folder and run the command again.";

pub const UNREADABLE_ENTRY: &str = "an entry that could not be read";

pub const UNLISTED_FOLDER: &str = "entries that could not be listed";

fn quoted(names: &[String]) -> String {
    let quote = |n: &String| match n.as_str() {
        UNREADABLE_ENTRY | UNLISTED_FOLDER => n.clone(),
        _ => format!("\"{n}\""),
    };
    names.iter().map(quote).collect::<Vec<_>>().join(", ")
}

pub fn folder_extra(names: &[String]) -> String {
    format!(
        "It holds {}. Start in a new folder that holds only .gitignore, .DS_Store and .env files.",
        quoted(names)
    )
}

pub fn env_not_ignored(names: &[String]) -> String {
    format!(
        ".gitignore does not cover {}, so a push could publish it. Add the line .env* to \
         .gitignore.",
        quoted(names)
    )
}

pub fn inside_git(work_tree: &Path) -> String {
    format!(
        "It is inside the Git work tree \"{}\". Start in a folder outside any Git repository.",
        work_tree.display()
    )
}

/// PRD-17 SC1: the agent must never see the record.
pub fn beside_goalcup(own: &Path) -> String {
    format!(
        "It and goalcup's folder \"{}\" hold each other or sit side by side. Start in a folder \
         elsewhere, or set GOALCUP_HOME to a folder away from it.",
        own.display()
    )
}

/// The line the push block reads; the value is never shown.
pub const TOKEN_LINE: &str = "\".env.local\" needs exactly one plain GH_TOKEN=<your token> line \
(no quotes, no export, no spaces, no Windows CRLF line ending). Fix it: the push block reads it.";

pub fn prompt_inside(file: &Path) -> String {
    format!(
        "The prompt file \"{}\" is inside the project folder. Move it out.",
        file.display()
    )
}

pub fn prompt_missing(file: &Path) -> String {
    format!(
        "The prompt file \"{}\" does not exist. A relative path is taken inside the project folder; \
         give a path outside it, such as ~/goal-prompt.txt.",
        file.display()
    )
}

/// A server message without its closing full stop and spaces, so the sentence around it adds one.
fn sentence(said: &str) -> String {
    said.trim_end_matches(['.', ' ']).to_string()
}

pub fn synced_folder(project: &Path) -> String {
    format!(
        "\"{}\" looks like a synced folder: a sync client may upload .env.local and your token. \
         A folder that is not synced is safer.",
        project.display()
    )
}

/// The entry lock is an `flock`, which NFS and SMB may not keep.
pub fn network_folder(dir: &Path, kind: &str) -> String {
    format!(
        "\"{}\" is on {kind}, where file locks may not hold. A folder on this computer's own \
         disk is safer.",
        dir.display()
    )
}

pub fn wsl(what: &str, drive: Option<&str>) -> String {
    match drive {
        None => "This is WSL1, which cannot run goalcup. Convert it to WSL2 and run goalcup there."
            .to_owned(),
        Some(fs) => format!(
            "{what} is on a Windows drive ({fs}). Use a folder in the Linux home (under ~)."
        ),
    }
}

// Setup (section 7). No line here names a folder or starts with `PROBLEM:` (section 9).
pub const GOALCUP_FOLDER: &str = "goalcup's folder (GOALCUP_HOME)";

/// `<harness> <version> (<path>)`; no version before the `--version` probe has run.
pub fn harness_found(name: &str, version: Option<&str>, program: &Path) -> String {
    let version = version.map(|v| format!(" {v}")).unwrap_or_default();
    format!("{name}{version} (\"{}\")", program.display())
}

pub fn not_installed(name: &str) -> String {
    format!("{name} is not installed. Install it, then run the command again.")
}

pub fn setup_needs_terminal(name: &str) -> String {
    format!(
        "Nothing was written and sign-in was not checked. Run goalcup setup in a terminal to sign in to {name}, or goalcup setup --yes to write its settings with no question: that answers yes to switching approval prompts off."
    )
}

pub fn no_harness(installed: &[&str]) -> String {
    let found = installed.join(", ");
    let found = if found.is_empty() { "none" } else { &found };
    format!("no harness picked (installed: {found}). Run: goalcup setup --harness <id>")
}

// A launch plan refusal (PRD-11 section 5): files and keys only.
pub fn refusal(r: &Refusal) -> String {
    match r {
        Refusal::HomeLocked { home } => {
            format!(
                "a run uses \"{}\" now. Run this again once it has ended.",
                home.display()
            )
        }
        Refusal::SettingSet { file, key } => format!(
            "\"{}\" sets {key}, which goalcup cannot run with. Remove it, then run this again.",
            file.display()
        ),
    }
}

pub fn settings_set(name: &str, home: &Path, update: bool, prompts: bool) -> String {
    let what = match (update, prompts) {
        (true, true) => "auto-update and approval prompts",
        (true, false) => "auto-update",
        (false, true) => "approval prompts",
        (false, false) => "nothing",
    };
    format!(
        "goalcup turned off {what} in {name}'s home \"{}\".",
        home.display()
    )
}

pub fn not_set(file: &Path, key: &str) -> String {
    let file = file.display();
    format!("goalcup could not set {key} in \"{file}\". Set it there yourself if you want it.")
}

pub fn not_written(path: &Path) -> String {
    let path = path.display();
    format!("goalcup could not write \"{path}\". Check that folder, then run this again.")
}

pub fn host_added(host: &str, file: &Path) -> String {
    format!(
        "goalcup will record {host} from the next part (during a run: goalcup seal, then goalcup \
         continue). Your harness must trust goalcup's certificate for it, which goalcup sets up. \
         Your hosts are in \"{}\".",
        file.display()
    )
}

pub fn host_refused(reason: &str) -> String {
    format!("goalcup cannot record that host: {reason}.")
}

pub const NEVER_HOST: &str = "a sign-in host, which goalcup never decrypts";

pub fn no_sleep_lock(why: &str) -> String {
    format!(
        "This computer may sleep during the run (no sleep lock: {why}). Keep it on mains power \
         with the lid open."
    )
}

pub const LID_NOTE: &str = "On a laptop the lock does not keep the Mac awake on battery or with the lid closed: use mains power and keep the lid open.";

pub const SERVER_OFF: &str = "Server check skipped: GOALCUP_SERVER=off, so nothing is uploaded.";

pub fn server_unreachable(e: &ServerError) -> String {
    let said = match e {
        ServerError::Transport(cause) => format!(
            "could not reach its server ({cause}). Check that this computer is online and that no \
             firewall blocks goalcup."
        ),
        e => format!("checked its server: {e}."),
    };
    format!("{said} A run needs it to start.")
}

pub fn approval_intro(mode: RunMode, name: &str) -> String {
    let what = match mode {
        RunMode::Practice => "this practice run",
        RunMode::Test => "this organizer test run",
        RunMode::Competition => "your run",
    };
    format!(
        "Approve {what} of {name} in your browser. Every run asks for its own approval; that is normal. \
         If you are signed out, the page first asks you to sign in to Agent Community, or to join if \
         you have no account, and then brings you back."
    )
}

pub fn approval_address(opened: bool, address: &str) -> String {
    let how = if opened {
        "Your browser opened the approval page. If not, open"
    } else {
        "Open"
    };
    format!("{how} this address: {address}")
}

pub fn approval_waiting(minutes: u64) -> String {
    format!("Waiting for your approval (the code expires in {minutes} min; Ctrl-C cancels).")
}

pub const STILL_TRYING: &str =
    "The server asked goalcup to wait, or did not answer. Still trying (Ctrl-C cancels).";

pub const APPROVED: &str = "Approved.";
pub const WHY_DENIED: &str = "you cancelled it in the browser";
pub const WHY_EXPIRED: &str = "the code expired";
pub const WHY_INTERRUPTED: &str = "you pressed Ctrl-C";

pub fn approval_stopped(why: &str) -> String {
    format!(
        "The approval did not finish: {why}. {NOTHING_CREATED} Run the command again to start over."
    )
}

pub fn approval_refused(said: &str) -> String {
    format!(
        "The server refused the approval request: {}. {NOTHING_CREATED}",
        sentence(said)
    )
}

/// Ctrl-C landed after the server opened the run and it was saved: nothing was launched.
pub fn opened_then_stopped(run: &str) -> String {
    format!(
        "You pressed Ctrl-C after run {run} was opened and saved. The harness was not started. \
         Its deadline keeps running. To go on, run: goalcup continue {run}"
    )
}

pub fn open_refused(said: &str) -> String {
    format!(
        "The server did not open the run: {}. {NOTHING_CREATED}",
        sentence(said)
    )
}

pub fn bad_answer() -> String {
    format!(
        "The server's answer was not one goalcup accepts. {NOTHING_CREATED} Run the command again; if it keeps happening, write to {SUPPORT_ADDRESS}."
    )
}

pub fn repo_name(given: &str) -> String {
    format!("\"{given}\" is not a repository name. Give it as <owner>/<name>. {NOTHING_CREATED}")
}

pub fn repo_missing(repo: &str) -> String {
    format!(
        "GitHub does not show {repo}: it does not exist yet, or it is private. Create it as a public repository, then run the command again. {NOTHING_CREATED}"
    )
}

pub fn repo_not_empty(repo: &str) -> String {
    format!(
        "{repo} already has commits. A run needs a new, empty, public repository: no README, .gitignore or license. {NOTHING_CREATED} \
         To go on with a run you already started, run: goalcup continue."
    )
}

pub const NO_GIT: &str = "git is not installed. Your agent needs it to push its repository.";

// PRD-05 section 12; `db` names a harness whose database is read whole.
pub fn masking(db: Option<&str>) -> String {
    let (and, db) = db.map_or(("and ", String::new()), |n| {
        ("", format!(", and {n}'s database"))
    });
    format!(
        "goalcup hides known secret shapes in memory, before anything is saved: API keys with a \
         known prefix, login headers, cookies, passwords in URLs, private keys, login tokens, values \
         named like `api_key`, `secret`, `token` or `password`, and your project's GitHub token. The \
         values of known keys found in your project's own files and in your environment are hidden \
         too, held in memory only and never written. A hidden value is replaced by stars of the same length. It cannot catch every secret. These \
         can still be recorded: a key the model repeats back in its reply, a key written right \
         after a letter, a digit or `_`, a short password, an AWS secret access key that is not in your environment or your project's `.env` files, most of an AWS session token, {and}a value with no known shape (for \
         example a line of `cat .env` whose name is not one of those){db}. Your email address and \
         your plan and credit balance are recorded. Raw records stay private. Secrets are cleaned \
         again on the server after the event, but that cannot catch every secret either. Use keys \
         you can revoke, and rotate every key after the run."
    )
}

/// PRD-10 section 3: how many key values the start could not add to masking (PRD-05 `skipped`).
pub fn not_masked(skipped: usize) -> Option<String> {
    match skipped {
        0 => None,
        1 => Some("1 key value was not added to masking.".to_owned()),
        n => Some(format!("{n} key values were not added to masking.")),
    }
}

pub const READY: &str = "Ready.
  Practice (10 minutes, no GitHub):
    d=$(mktemp -d) && cd \"$d\" && goalcup start --practice
  Your run, inside the start window, from your empty project folder, with the prompt saved outside it:
    goalcup start --repo <you>/<repo> --prompt ~/goal-prompt.txt";

// Times and sizes.

fn day_and_time(secs: u64) -> (String, String) {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // `YYYY-MM-DDTHH:MM:SSZ`, fixed width.
    let stamp = goalcup_format::dump::wall(secs.saturating_mul(1_000_000_000));
    let month: usize = stamp[5..7].parse().unwrap_or(1);
    let day: u32 = stamp[8..10].parse().unwrap_or(1);
    // 1970-01-01 was a Thursday.
    let weekday = DAYS[((secs / 86_400 + 4) % 7) as usize];
    let date = format!("{weekday} {day} {}", MONTHS[month.clamp(1, 12) - 1]);
    (date, stamp[11..19].to_owned())
}

fn local(unix: u64) -> (u64, i64, String) {
    let (off, zone) = super::local_offset(unix).unwrap_or((0, String::new()));
    let at = u64::try_from(i64::try_from(unix).unwrap_or(i64::MAX).saturating_add(off));
    (at.unwrap_or(0), off, zone)
}

pub fn local_clock(unix: u64) -> String {
    let (at, off, zone) = local(unix);
    let (day, time) = day_and_time(at);
    if off == 0 {
        return format!("{day}, {} UTC", &time[..5]);
    }
    let a = off.unsigned_abs();
    let zone = if zone.is_empty() || !zone.chars().all(|c| c.is_ascii_alphabetic()) {
        format!(
            "UTC{}{:02}:{:02}",
            if off < 0 { '-' } else { '+' },
            a / 3600,
            a % 3600 / 60
        )
    } else {
        zone
    };
    let (utc_day, utc) = day_and_time(unix);
    let date = if utc_day == day {
        String::new()
    } else {
        format!("{utc_day}, ")
    };
    format!("{day}, {} {zone} ({date}{} UTC)", &time[..5], &utc[..5])
}

pub fn local_time(unix: u64, seconds: bool) -> String {
    let (_, time) = day_and_time(local(unix).0);
    if seconds { time } else { time[..5].to_owned() }
}

pub fn left_words(secs: u64) -> String {
    match secs {
        0..60 => "less than a minute left".to_owned(),
        60..3600 => format!("{} min left", secs / 60),
        _ => format!("{} h {} min left", secs / 3600, secs % 3600 / 60),
    }
}

pub fn end_words(deadline: u64, now: u64) -> String {
    match deadline.checked_sub(now) {
        Some(left) if left > 0 => format!("{}, {}", local_clock(deadline), left_words(left)),
        _ => local_clock(deadline),
    }
}

pub fn ends_line(deadline: u64, now: u64) -> String {
    let word = if deadline > now { "Ends" } else { "Ended" };
    format!("{word}: {}.", end_words(deadline, now))
}

pub fn size_words(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} bytes"),
        1000..1_000_000 => format!("{} kB", bytes / 1000),
        1_000_000..10_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{} MB", bytes / 1_000_000),
    }
}

pub fn span_words(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0 => "under 1 s".to_owned(),
        1..60 => format!("{s} s"),
        60..3600 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn exit_words(exit: Exit) -> String {
    match exit {
        Exit::Code(c) => format!("exit code {c}"),
        Exit::Signal(s) => format!("signal {s}"),
    }
}

/// A GAP reason by its name, in plain words (section 5 table); unknown reasons read `other (n)`.
pub fn gap_words(name: &str) -> String {
    match name {
        "memory_guard" => "under heavy load",
        "recorder_down" => "recording was off",
        "unsupported_encoding" | "decode_failed" => "a reply in a form goalcup cannot read",
        "h2_unsupported" => "a connection goalcup could not follow",
        "protocol_other" => "a connection in a form goalcup does not read",
        "source_changed" => "a session file was replaced or cut short",
        "tls_refused" => "the program refused the recorder",
        "pinned" => "the host list says to pass it through unread",
        "cut_at_seal" => "still arriving when the part ended",
        "mask_failed" => "goalcup could not check it for secrets, so it dropped it",
        "upstream_untrusted" => "the model service's certificate was not one goalcup trusts",
        "upstream_handshake_failed" => "the connection to the model service did not complete",
        "after_stop" => "sent after the agent ended",
        _ => {
            let n = name
                .strip_prefix("other(")
                .and_then(|n| n.strip_suffix(')'));
            return format!("other ({})", n.unwrap_or(name));
        }
    }
    .to_owned()
}

fn host_list(hosts: &[(&str, u64)]) -> String {
    let list: Vec<String> = hosts.iter().map(|(h, n)| format!("{h} {n}")).collect();
    list.join(", ")
}

// Status (section 4).
pub const NO_RUN_YET: &str = "There is no run on this computer yet. First run: goalcup setup. \
Then try: goalcup start --practice";

pub fn no_such_part(arg: &str) -> String {
    format!(
        "There is no run or part {arg} on this computer. Run goalcup status to see the newest run."
    )
}

pub fn status_unreadable(path: &Path) -> String {
    format!(
        "goalcup could not read \"{}\", so it cannot say how this part is doing. Write to {SUPPORT_ADDRESS}.",
        path.display()
    )
}

pub fn status_torn_stopped(run: &str) -> String {
    format!(
        "This part has stopped and its status file cannot be read (a power loss does this). To go \
         on, run: goalcup continue {run}. If time is up for this run, run: goalcup seal"
    )
}

pub const FINISHED: &str = "Recording: finished at";

/// The recording state line (section 4 table); `run` is the run id for the continue line.
pub fn state_line(state: &State, run: &str) -> String {
    let t = |at: u64| local_time(at, true);
    let off = |since: u64| format!("{PROBLEM} Recording is off since {}: ", t(since));
    let go_on = format!("To go on, run: goalcup continue {run}");
    match *state {
        State::Sealed { at } => {
            format!(
                "{FINISHED} {}. Nothing is recorded now.",
                local_time(at, false)
            )
        }
        State::Restarting { since } => format!("Recording is restarting (since {}).", t(since)),
        State::OffRestarting { since } => format!(
            "{}it did not come back after a restart, most often because the disk is full. Your \
             agent keeps working; this time will show as a gap. Free space on the disk, outside the \
             project folder. If it stays off, write to {SUPPORT_ADDRESS}.",
            off(since)
        ),
        State::Recover { since } => format!(
            "{}goalcup stopped, so your agent cannot reach the model service. Your agent is still \
             running. Run: goalcup recover",
            off(since)
        ),
        State::Continue { since } => format!("{}goalcup is not running. {go_on}", off(since)),
        State::Over { since } => format!(
            "{}goalcup is not running. Time is up for this run. To close the part, run: goalcup seal",
            off(since)
        ),
        State::Stale { since } => format!(
            "{PROBLEM} goalcup has not updated this run since {}. The computer may have slept or \
             restarted. {go_on}",
            local_time(since, false)
        ),
        State::Null { since } => format!(
            "{}it stopped right after each restart, so goalcup lets your agent's traffic pass \
             unrecorded for now. Your agent keeps working. goalcup tries again at most 5 minutes \
             apart until the run ends. The server is told. If the disk is full, free space on it, \
             outside the project folder. If it stays off, write to {SUPPORT_ADDRESS}.",
            off(since)
        ),
        State::NotAnswering { since } => format!(
            "Recording is not answering since {}. Your agent is not slowed.",
            t(since)
        ),
        State::Losing { streams, bytes } => format!(
            "Recording is losing data now: {} a gap ({} so far). Your agent is not slowed. The end \
             screen will say how much.",
            plural(
                streams,
                "connection or file has",
                "connections or files have"
            ),
            size_words(bytes)
        ),
        State::WriterSlow { secs } => {
            format!("Recording is behind: nothing written for {secs} s. Your agent is not slowed.")
        }
        State::Recording => "Recording: on.".to_owned(),
    }
}

pub fn status_head(mode: Option<RunMode>, name: &str, state: &State) -> String {
    let kind = match mode {
        Some(RunMode::Practice) => "practice run",
        Some(RunMode::Test) => "organizer test run",
        // A dry run and the competition run look the same here.
        Some(RunMode::Competition) | None => "run",
    };
    format!("Your {kind} with {name}: {}.", state.word())
}

pub fn harness_line(name: &str, alive: bool, exit: Option<Exit>, started: bool) -> String {
    match (started, alive, exit) {
        (false, ..) => format!("{name}: not started yet."),
        (_, true, _) => format!("{name}: running."),
        (_, _, Some(e)) => format!("{name}: exited ({}).", exit_words(e)),
        _ => format!("{name}: not running."),
    }
}

pub fn written_line(requests: u64, hosts: &[(&str, u64)], whole: u64, holes: u64) -> String {
    let mut line = format!(
        "Written in this part: {}",
        plural(
            requests,
            "request to model hosts",
            "requests to model hosts"
        )
    );
    if !hosts.is_empty() {
        line += &format!(" ({})", host_list(hosts));
    }
    if holes > 0 {
        line += &format!("; {whole} whole, {holes} with missing parts");
    }
    line + "."
}

pub fn parts_line(words: &[&str]) -> String {
    let each: Vec<String> = words
        .iter()
        .enumerate()
        .map(|(i, w)| format!(" Part {} {w}.", i + 1))
        .collect();
    format!("Parts: {}.{}", words.len(), each.concat())
}

pub fn problems_head(n: usize) -> String {
    format!("Problems:{}", if n == 0 { " none." } else { "" })
}

pub fn quiet_proxy(name: &str) -> String {
    format!(
        "{PROBLEM} No model request was written for 10 minutes, but {name}'s session files grew. \
         It may not be using the recording proxy. Its session files are still recorded. If it uses \
         a model service goalcup does not know, see goalcup setup --record-host."
    )
}

pub fn no_request_yet() -> String {
    format!(
        "{PROBLEM} No model request was written yet. If your agent is working, it may not use the \
         recording proxy. Give it a few minutes, then run goalcup status again. If this stays \
         after 10 minutes of work, write to {SUPPORT_ADDRESS}."
    )
}

pub fn native_missing(row: &str, name: &str) -> String {
    format!(
        "goalcup has found no {row} file for {name} yet. Its session may be stored somewhere \
         goalcup does not read."
    )
}

pub fn native_missing_redirect(row: &str, name: &str, var: &str) -> String {
    format!(
        "goalcup has found no {row} file for {name} in its goalcup home. If this build no longer \
         reads {var}, its sessions go to your usual folder and are not recorded; model requests \
         still are."
    )
}

pub fn native_other_device(path: &str, name: &str) -> String {
    format!(
        "goalcup does not read {path} for {name}: it is on another disk. Session files there are \
         not recorded."
    )
}

/// With `ended`, the part has ended: no advice to seal it.
pub fn long_tunnel(host: &str, minutes: Option<u64>, up: u64, ended: bool) -> String {
    let what = minutes.map_or_else(
        || format!("received {} from your agent", size_words(up)),
        |m| format!("streamed data for {}", plural(m, "minute", "minutes")),
    );
    let now = match ended {
        true => ".",
        false => ": to start one now, run goalcup seal, then goalcup continue.",
    };
    format!(
        "{PROBLEM} {host} {what} and was not recorded. If it is a model service, run: goalcup \
         setup --record-host {host}. goalcup records it from the next part{now}"
    )
}

/// A host the proxy passes through on purpose (telemetry, GitHub, a package registry): information, not a problem.
pub fn expected_tunnel(host: &str) -> String {
    format!("Not recorded, expected (not a model service): {host}.")
}

/// A listed host tunnelled unread, by its GAP reason name (or note `ca_refused`).
pub fn listed_tunnel(host: &str, reason: &str) -> String {
    match reason {
        "tls_refused" => format!(
            "{PROBLEM} Not recorded: {host} refused the recorder (it checks its own certificates). \
             Its traffic passed through unread."
        ),
        "upstream_untrusted" => format!(
            "{PROBLEM} Not recorded: {host}'s certificate is not one goalcup trusts (a company \
             proxy?), so goalcup passed it through unread."
        ),
        _ => format!(
            "{PROBLEM} Not recorded: {host} ({}). Its traffic passed through unread.",
            gap_words(reason)
        ),
    }
}

pub fn parse_stopped(host: Option<&str>, at: Option<u64>) -> String {
    let to = host.map(|h| format!(" to {h}")).unwrap_or_default();
    let when = at
        .map(|t| format!(" at {}", local_time(t, false)))
        .unwrap_or_default();
    format!(
        "Recording of one connection{to} stopped{when}; its traffic still passes. Requests on it \
         after that are not recorded."
    )
}

pub fn local_model(host: &str) -> String {
    format!("Calls to a model on this computer ({host}) are not recorded.")
}

pub fn fd_limit(limit: Option<u64>) -> String {
    let limit = limit.map(|n| format!(" (limit {n})")).unwrap_or_default();
    format!("Many connections are open at once{limit}. New ones wait a moment; none is refused.")
}

pub fn harness_changed(name: &str) -> String {
    format!(
        "{name} changed on disk during the run (an update?). goalcup keeps recording; the record shows when."
    )
}

pub fn fail_closed(bytes: u64) -> String {
    format!(
        "goalcup hid {} it could not check for secrets in time. Those bytes are stars in the record.",
        size_words(bytes)
    )
}

pub fn unknown_note(what: &str) -> String {
    format!("goalcup noted: {what}.")
}

fn note_str<'a>(n: &'a Value, key: &str) -> Option<&'a str> {
    n.get(key).and_then(Value::as_str)
}

/// The notes the end screen leaves out: they lose nothing, or (`ca_refused`) its tunnel line
/// already names the loss.
const NOT_END_LOSSES: &[&str] = &["fd_limit", "harness_changed", "version_note", "ca_refused"];

/// The line of each note (section 4), each once: what `goalcup status` lists. With `ended` (the
/// end screen, and `goalcup status` of a sealed part), only the losses, worded for a part that
/// has ended. A missing session row is no loss once a `native_found` note names that row.
pub fn note_lines(notes: &[Value], name: &str, ended: bool) -> Vec<String> {
    let found = |row: Option<&str>| {
        notes
            .iter()
            .any(|n| note_str(n, "what") == Some("native_found") && note_str(n, "row") == row)
    };
    let mut out: Vec<String> = Vec::new();
    for n in notes {
        let host = note_str(n, "host");
        let what = note_str(n, "what");
        if ended && what.is_some_and(|w| NOT_END_LOSSES.contains(&w)) {
            continue;
        }
        let line = match what {
            Some("native_missing") if found(note_str(n, "row")) => continue,
            Some("native_missing") => {
                let row = note_str(n, "row").unwrap_or("session");
                match note_str(n, "redirect") {
                    Some(var) => native_missing_redirect(row, name, var),
                    None => native_missing(row, name),
                }
            }
            Some("native_other_device") => {
                native_other_device(note_str(n, "path").unwrap_or("a folder"), name)
            }
            Some("long_tunnel") if n.get("expected") == Some(&Value::Bool(true)) => continue,
            Some("long_tunnel") => {
                let num = |k: &str| n.get(k).and_then(Value::as_u64);
                let minutes =
                    (note_str(n, "why") == Some("stream")).then(|| num("secs").unwrap_or(0) / 60);
                let up = num("up").unwrap_or(0);
                long_tunnel(host.unwrap_or("a host"), minutes, up, ended)
            }
            Some("ca_refused") => listed_tunnel(host.unwrap_or("a host"), "tls_refused"),
            Some("parse_stopped") => {
                parse_stopped(host, note_str(n, "at").and_then(super::unix_of))
            }
            Some("version_note") => match note_str(n, "say") {
                Some(say) => say.to_owned(),
                None => continue,
            },
            Some("local_model") => local_model(host.unwrap_or("a local address")),
            Some("fd_limit") => fd_limit(n.get("limit").and_then(Value::as_u64)),
            Some("harness_changed") => harness_changed(name),
            Some(what) if !goalcup_format::NOTES.contains(&what) => unknown_note(what),
            _ => continue,
        };
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

/// Hosts the proxy tunnelled on purpose (the `expected` flag on a `long_tunnel` note): plain
/// information, never a problem, with no advice.
pub fn expected_lines(notes: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in notes {
        if note_str(n, "what") == Some("long_tunnel")
            && n.get("expected") == Some(&Value::Bool(true))
        {
            let line = expected_tunnel(note_str(n, "host").unwrap_or("a host"));
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    out
}

pub fn after_seal(name: &str, bytes: u64, hosts: &[String]) -> String {
    format!(
        "Programs {name} started sent {} after this part ended{}; that was not recorded.",
        size_words(bytes),
        listed(hosts)
    )
}

fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        _ => format!(" ({})", items.join(", ")),
    }
}

pub fn agent_exited(name: &str, exit: Exit, until: &str, run: &str) -> String {
    format!(
        "{} The run is still open until {until}. To go on, run: goalcup continue {run}",
        has_exited(name, exit)
    )
}

// The end screen (section 5).
pub const PART_RECORDED: &str = "What this part recorded (on this computer):";

pub const NOTHING_LOST: &str = "Nothing was lost.";

pub fn has_exited(name: &str, exit: Exit) -> String {
    format!("{name} has exited ({}).", exit_words(exit))
}

pub fn still_open(until: &str) -> String {
    format!("Your run is still open until {until}.")
}

pub fn continue_now(run: &str) -> String {
    format!("To go on, run: goalcup continue {run} (you can do it in another terminal now).")
}

pub fn no_request_written(name: &str, pinned: Option<&str>) -> String {
    match pinned {
        Some(host) => format!(
            "No model request was written. The host list says to pass {host} through unread, so its traffic was not recorded."
        ),
        None => format!(
            "No model request was written. {name} may not use the recording proxy, or it made no call."
        ),
    }
}

pub fn requests_written(n: u64, hosts: &[(&str, u64)]) -> String {
    format!(
        "{} written: {}.",
        plural(n, "request to model hosts", "requests to model hosts"),
        host_list(hosts)
    )
}

pub fn whole_and_lost(whole: u64, holes: u64, lost: u64) -> String {
    let holes =
        (holes > 0).then(|| format!("{whole} of them written whole, {holes} with missing parts."));
    let lost = (lost > 0).then(|| format!("{} was not recorded.", size_words(lost)));
    let parts: Vec<String> = holes.into_iter().chain(lost).collect();
    parts.join(" ")
}

pub fn gaps_line(n: u64, unknown: bool) -> String {
    let what = if unknown {
        "of unknown size: some data was not recorded there"
    } else {
        "with no byte known lost"
    };
    format!("The record has {} {what}.", plural(n, "gap", "gaps"))
}

pub fn session_files(files: u64, bytes: u64) -> String {
    format!(
        "{}, {}.",
        plural(files, "session file", "session files"),
        size_words(bytes)
    )
}

/// `Off in this part: 1 time, 2 min 30 s in total.`
pub fn off_line(spans: u64, ms: u64) -> String {
    match (spans, ms) {
        (0, 0) => "Off in this part: never.".to_owned(),
        _ => format!(
            "Off in this part: {}, {} in total.",
            plural(spans, "time", "times"),
            span_words(ms)
        ),
    }
}

pub fn off_total(spans: u64, ms: u64) -> String {
    if spans == 0 && ms == 0 {
        return "Recording was never off.".to_owned();
    }
    format!(
        "Recording was off {}, {} in total.",
        plural(spans, "time", "times"),
        span_words(ms)
    )
}

pub fn tunnel_listed(host: &str, reason: &str, conns: u64, bytes: u64) -> String {
    format!(
        "Not recorded, passed through unread: {host} ({}; {}, {}).",
        gap_words(reason),
        plural(conns, "connection", "connections"),
        size_words(bytes)
    )
}

pub fn tunnels_unlisted(shown: &[(&str, u64, u64)], more: usize) -> String {
    let list: Vec<String> = shown
        .iter()
        .map(|(h, c, b)| {
            format!(
                "{h} ({}, {})",
                plural(*c, "connection", "connections"),
                size_words(*b)
            )
        })
        .collect();
    let more = if more == 0 {
        String::new()
    } else {
        format!(", and {}", plural(more as u64, "more host", "more hosts"))
    };
    format!(
        "Not recorded, passed through unread: {}{more}.",
        list.join(", ")
    )
}

pub fn cut_files(files: u64, bytes: u64) -> String {
    format!(
        "{} still growing at the end; their last {} were not read in time.",
        plural(files, "session file was", "session files were"),
        size_words(bytes)
    )
}

pub fn outlived(name: &str, count: u64, programs: &[String]) -> String {
    format!(
        "{} {name} started were still running at the end{}. goalcup did not stop them.",
        plural(count, "program", "programs"),
        listed(programs)
    )
}

pub const RECOVERED: &str = "This part ended without goalcup (the computer stopped, or goalcup was \
killed).";

pub fn details_at(log: &Path) -> String {
    format!("Details for support are in \"{}\"", log.display())
}

// Upload (PRD-06 section 10): bytes only.
const LOCAL_ONLY: &str = "Upload: none. This run stays on this computer.";

fn class_words(class: Class) -> &'static str {
    match class {
        Class::Network => "no network",
        Class::ServerBusy => "the server is busy",
        Class::Refused => "the server refused it",
        Class::Stuck => "the copies differ",
        Class::Internal => "a fault in goalcup",
    }
}

/// Who sends what a part still has waiting.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sends {
    /// The recorder's upload thread: it goes up by itself.
    Recorder,
    /// `goalcup upload` or `goalcup seal`, for as long as it runs.
    Command,
    /// Nothing: the participant has to run `goalcup upload`.
    Nobody,
}

impl Sends {
    /// With no command sending: nobody once nothing sends the part by itself (`end`).
    pub fn left(end: bool) -> Sends {
        if end { Sends::Nobody } else { Sends::Recorder }
    }
}

/// The `Upload:` line of `upload.json` at `now`. When nothing will send the part by itself
/// (`Sends::Nobody`), bytes still waiting, or an end the server has not heard, name `goalcup
/// upload` and `upload_by`; after `upload_by` they cannot be sent (section 5 rule 8).
pub fn upload_line(u: &UploadJson, now: u64, who: Sends) -> String {
    let end = who == Sends::Nobody;
    let t = |s: Option<&String>| s.map(String::as_str).and_then(super::unix_of);
    let by_at = t(u.upload_by.as_ref());
    let by = by_at.map(local_clock);
    let (err, waiting) = (u.last_error.as_ref(), size_words(u.waiting_bytes));
    let raw = u.confirmed.as_ref().map_or(0, |c| c.raw);
    let goes = matches!(
        u.state,
        Upload::Sending | Upload::CaughtUp | Upload::Waiting
    );
    let closed = || {
        let on = by.as_ref().map(|b| format!(" on {b}")).unwrap_or_default();
        format!(
            "Upload: the server closed this run{on}. {waiting} stays on this computer and cannot \
             be sent."
        )
    };
    if u.waiting_bytes > 0
        && (goes || u.state == Upload::Refused)
        && by_at.is_some_and(|b| now >= b)
    {
        return closed();
    }
    // Everything is up, but the server has not heard that the part ended.
    let end_unsent =
        u.state == Upload::Waiting && u.final_ == Final::None && by_at.is_none_or(|b| now < b);
    if end && goes && (u.waiting_bytes > 0 || end_unsent) {
        let before = by
            .as_ref()
            .map(|b| format!(" before {b}"))
            .unwrap_or_default();
        let what = if u.waiting_bytes == 0 {
            "the server holds everything but has not heard that this part ended".to_owned()
        } else {
            format!("{waiting} still waits on this computer")
        };
        let safe = if u.waiting_bytes == 0 {
            ""
        } else {
            " Nothing is lost yet."
        };
        return format!("Upload: {what}. Run goalcup upload{before}, when you are online.{safe}");
    }
    match u.state {
        Upload::Local => LOCAL_ONLY.to_owned(),
        Upload::Sending | Upload::CaughtUp => {
            let Some(at) = t(u.confirmed.as_ref().map(|c| &c.at)).or(t(u.last_ok.as_ref())) else {
                return "Upload: sending; the server holds nothing of this part yet.".to_owned();
            };
            let ago = match now.saturating_sub(at) {
                s @ 0..60 => format!("{s} s"),
                s @ 60..3600 => format!("{} min", s / 60),
                s => span_words(s * 1000),
            };
            // One chunk may take hours on a slow link: say that sending goes on.
            let more = if u.state == Upload::Sending && u.waiting_bytes > 0 {
                format!(" {waiting} more is being sent now.")
            } else {
                String::new()
            };
            format!(
                "Upload: the server holds everything up to {} ({ago} ago).{more}",
                local_time(at, false)
            )
        }
        Upload::Waiting => {
            let since = t(u.last_ok.as_ref()).or(t(err.map(|e| &e.at)));
            let since = since.map_or(" yet".to_owned(), |s| {
                format!(" since {}", local_time(s, false))
            });
            let why = err
                .map(|e| format!(" ({})", class_words(e.class)))
                .unwrap_or_default();
            // A command sends only while it runs: "by itself" would be false for it.
            let trying = " This command keeps trying until you stop it.";
            let rest = match (who, u.waiting_bytes > 0) {
                (Sends::Command, true) => format!(" {waiting} waits here.{trying}"),
                (Sends::Command, false) => trying.to_owned(),
                (Sends::Recorder | Sends::Nobody, true) => {
                    format!(" {waiting} waits here and goes up by itself.")
                }
                (Sends::Recorder | Sends::Nobody, false) => String::new(),
            };
            format!("Upload: not reaching the server{since}{why}.{rest} Nothing is lost.")
        }
        Upload::Refused => {
            let status = err
                .and_then(|e| e.status)
                .map(|s| format!(" ({s})"))
                .unwrap_or_default();
            // With no recorder (`end`) nothing keeps trying.
            let tail = if end {
                format!("Nothing more is sent. Write to {SUPPORT_ADDRESS}.")
            } else {
                format!("It keeps trying. If this lasts, write to {SUPPORT_ADDRESS}.")
            };
            format!("Upload: the server refuses this run{status}. {tail}")
        }
        Upload::Stuck => format!(
            "Upload: stopped. The server's copy and this computer's copy differ at byte {raw}. \
             Nothing more is sent. Write to {SUPPORT_ADDRESS}."
        ),
        Upload::Done if u.keep => {
            "Upload: done. Every record file is kept on this computer (GOALCUP_KEEP_PARTS)."
                .to_owned()
        }
        Upload::Done => {
            let n = u.pruned.parts;
            let removed = (n > 0).then(|| {
                format!(
                    " Removed here: {} the server holds.",
                    plural(n, "record file", "record files")
                )
            });
            format!(
                "Upload: done. The server holds this part's whole record ({}).{}",
                size_words(raw),
                removed.unwrap_or_default()
            )
        }
        Upload::Closed => closed(),
    }
}

// Time left (section 10): the agent may run it too.
fn advice(practice: bool) -> &'static str {
    if practice {
        "This is a practice run: it needs no repository, so there is nothing to push."
    } else {
        "Push your work to main often: work not pushed to main when the run stops is not judged."
    }
}

pub fn time_left(stop: u64, now: u64, practice: bool) -> String {
    // Not `end_words` alone: at 0 it prints the clock with no "left".
    if stop.saturating_sub(now) >= 60 {
        format!(
            "The run stops on {}. {}",
            end_words(stop, now),
            advice(practice)
        )
    } else {
        format!("Less than a minute left. {}", advice(practice))
    }
}

pub const TIME_IS_UP: &str = "Time is up.";

pub fn time_left_unknown(practice: bool) -> String {
    format!(
        "{} The time left is unknown right now: goalcup has no fresh word from the server.",
        advice(practice)
    )
}

pub const NO_OPEN_RUN_TIME_LEFT: &str =
    "No run is open on this computer, so there is no time left to show.";

// Push block and `--prompt` (section 8).
pub const PUSH_FRAME: &str = "Your first message must start with these lines. Without them your \
agent cannot push, and you may not send them later.";

/// After the push lines on `continue` when `start` never wrote the first message.
pub const PROMPT_AFTER_PUSH: &str =
    "If you gave goalcup start a --prompt, put it after these lines, in the same first message.";

/// `continue` once an earlier part wrote a model request (D73, RULES "One prompt"). A harness's
/// warm-up request counts, so a part can end with one written and the first message never sent.
pub const KEEP_GOING: &str = "Type only \"keep going\" and press Enter, now and each time the \
agent stops. Do not paste the first message or the push lines again. If you never sent your \
first message, paste it once from first-message.txt in the run's folder.";

pub fn first_message(file: &Path, copied: bool) -> String {
    let clip = if copied { "on your clipboard and " } else { "" };
    format!(
        "Your first message (the push block, then your prompt) is {clip}in {}. Paste it once as your first message and press Enter.",
        file.display()
    )
}

/// `status` of a run whose newest part was never started (Ctrl-C after the open).
pub fn not_launched(run: &str, name: &str) -> String {
    format!(
        "Run {run} was opened but {name} was not started. To go on, run: goalcup continue {run}"
    )
}

/// The `status` line for the file holding the first message.
pub fn first_message_line(file: &Path) -> String {
    format!("First message: {}", file.display())
}

pub fn prompt_not_utf8(file: &Path) -> String {
    format!(
        "{} is not UTF-8 text, so goalcup cannot send it as your prompt.",
        file.display()
    )
}

pub fn prompt_unreadable(file: &Path, why: &str) -> String {
    format!(
        "goalcup cannot read your prompt file {}: {why}.",
        file.display()
    )
}

pub const SEAL_INSIDE: &str = "goalcup seal runs outside your agent. Run it in another terminal.";

pub fn seal_already(run: &str) -> String {
    format!(
        "This part has already ended, so there is nothing to seal. To go on, run: goalcup continue {run}"
    )
}

pub fn seal_still_recording(run: &str) -> String {
    format!(
        "This part is still recording, so it cannot be sealed this way. See: goalcup status {run}"
    )
}

pub fn seal_dead_harness_left(name: &str) -> String {
    format!(
        "{name} is still running and was not stopped. goalcup recover would have kept recording it."
    )
}

pub fn seal_dead_harness_unknown(name: &str) -> String {
    format!(
        "If {name} is still open in another terminal, close it there before you run goalcup continue."
    )
}

/// `stops` names the harness this seal ends: one that runs under the watchdog that started it.
pub fn seal_question(stops: Option<&str>) -> String {
    let stops = stops.map(|n| format!("stops {n} and ")).unwrap_or_default();
    format!("Sure? This {stops}ends this part. [y/N] ")
}

pub fn seal_not_confirmed(recording: bool) -> String {
    let still = if recording {
        " The part is still recording."
    } else {
        ""
    };
    format!("Nothing was changed.{still}")
}

pub const SEAL_NEEDS_TERMINAL: &str = "goalcup seal needs a terminal to ask first. To end the part without asking, run: goalcup seal --yes";

pub const SEAL_WAIT: &str =
    "Ending the part and finishing its record files. This can take a minute.";

pub const SEAL_STILL: &str =
    "Still finishing the record files. Ctrl-C here leaves the seal running.";

pub fn seal_stopped(name: &str) -> String {
    format!("goalcup seal stopped {name}.")
}

pub fn seal_harness_left(name: &str) -> String {
    format!(
        "{name} is still running, and nothing is recording it now. End it yourself (Ctrl-C in its terminal)."
    )
}

pub fn seal_could_not() -> String {
    format!("goalcup could not finish the part. Write to {SUPPORT_ADDRESS}.")
}

// Interactive setup.
pub fn no_prompts_question(name: &str) -> String {
    format!(
        "{name} will run for days with nobody watching. goalcup can set it to never stop and ask \
         for approval (it can then change any file you can). Use this for runs with goalcup?"
    )
}

/// After an answer to the approval question that is neither a yes nor a no.
pub const ANSWER_Y_OR_N: &str = "Please answer y or n.";

pub fn no_prompts_flag(name: &str) -> String {
    format!("goalcup will start {name} with its automatic approval flag.")
}

/// Says what goalcup did, never what the harness will do: an earlier yes, or the participant, may
/// have switched its approvals off already.
pub fn no_prompts_left(name: &str) -> String {
    format!(
        "goalcup leaves {name}'s approval settings as they are: settings an earlier goalcup \
         setup wrote stay in place. If {name} stops to ask for approval during a run, it waits and \
         you are not allowed to answer. To turn approvals off, run goalcup setup again and answer \
         Y."
    )
}

// The start screen and its refusals.
pub const NEEDS_REPO: &str = "a competition run needs --repo <owner>/<name>, its new, empty, public \
GitHub repository. To try goalcup first with no GitHub, run: goalcup start --practice";

pub fn token_refused() -> String {
    format!(
        "GitHub does not accept the token in .env.local. Make a new one and try again. {NOTHING_CREATED}"
    )
}

pub const NO_HARNESS_SAVED: &str = "No harness is set up yet. Run: goalcup setup";

/// The end screen's first line when the harness never started; `kind` is the logged io error.
pub fn harness_not_started(name: &str, kind: Option<&str>, run: &str) -> String {
    // `PermissionDenied` reads "permission denied".
    let words = |k: &str| {
        k.chars().enumerate().fold(String::new(), |mut s, (i, ch)| {
            if ch.is_uppercase() && i > 0 {
                s.push(' ');
            }
            s.extend(ch.to_lowercase());
            s
        })
    };
    match kind.map(words) {
        Some(kind) => format!(
            "{name} did not start ({kind}). Check that it runs on its own, then run goalcup \
             continue {run}."
        ),
        None => format!("{name} did not start."),
    }
}

pub fn mask_refused() -> String {
    format!("goalcup could not set up masking, so nothing was started. Write to {SUPPORT_ADDRESS}.")
}

pub fn run_kind(mode: RunMode) -> &'static str {
    match mode {
        RunMode::Practice => "Practice run.",
        RunMode::Test => "Organizer test run.",
        RunMode::Competition => "Your run.",
    }
}

/// The harness version could not be read. The upload sentence is said only when there is an upload,
/// because the upload carries "unknown".
/// The one start line for an unread version; `rules` names whose rules apply, on a connector with
/// `[[versions]]` rows.
pub fn version_unread(name: &str, upload: bool, rules: Option<&str>) -> String {
    let with = rules.map_or_else(String::new, |r| format!(", with the rules for {r}"));
    let said = format!("{name}'s version could not be read, so the run starts without it{with}.");
    if upload {
        format!("{said} The upload says unknown.")
    } else {
        said
    }
}

pub fn upload_to(host: Option<&str>) -> String {
    match host {
        None => "Upload: off (GOALCUP_SERVER=off), so this run has no end time and its record files stay on this computer.".to_owned(),
        Some(h) => format!("Upload: to {h}, every 5 minutes."),
    }
}

/// `os` is the tiers row's (`darwin-arm64`), `host_os` is `std::env::consts::OS`; `""` names none.
pub fn tier_line(
    name: &str,
    version: Option<&str>,
    tier: &str,
    builds: &[(String, String)],
    host_os: &str,
) -> String {
    let label = |os: &str| match os.split('-').next().unwrap_or_default() {
        "darwin" | "macos" => "macOS".to_owned(),
        "linux" => "Linux".to_owned(),
        other => other.to_owned(),
    };
    let host = label(host_os);
    // Builds on this OS (or with no OS) first; with none, every build under its own OS.
    let near = |(_, os): &&(String, String)| label(os).is_empty() || label(os) == host;
    let here: Vec<&(String, String)> = builds.iter().filter(near).collect();
    let pool = if here.is_empty() {
        builds.iter().collect()
    } else {
        here.clone()
    };
    // "0.22.6, 0.22.5 (macOS), 0.22.5 (Linux)": versions grouped by OS, in order.
    let on = |list: &[&(String, String)]| {
        let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
        for (v, os) in list {
            let os = label(os);
            match groups.iter_mut().find(|(o, _)| *o == os) {
                Some((_, vs)) if vs.contains(&v.as_str()) => {}
                Some((_, vs)) => vs.push(v),
                None => groups.push((os, vec![v])),
            }
        }
        let group = |(os, vs): &(String, Vec<&str>)| match os.is_empty() {
            true => vs.join(", "),
            false => format!("{} ({os})", vs.join(", ")),
        };
        groups.iter().map(group).collect::<Vec<_>>().join(", ")
    };
    let same =
        "goalcup records it the same way; goalcup status says if model requests are missing.";
    let who = version.map_or_else(|| name.to_owned(), |v| format!("{name} {v}"));
    let this: Vec<&(String, String)> = pool
        .iter()
        .copied()
        .filter(|(b, _)| Some(b.as_str()) == version)
        .collect();
    match (tier, version) {
        ("verified", _) if pool.is_empty() => format!(
            "{who}: not verified. goalcup records what reaches it; goalcup status says if model requests are missing."
        ),
        ("verified", None) => {
            let not_here = if here.is_empty() && !host.is_empty() {
                format!(", not on {host}")
            } else {
                String::new()
            };
            format!(
                "{name}: verified with goalcup on {}{not_here}; goalcup cannot say the build here is one of those.",
                on(&pool)
            )
        }
        ("verified", Some(v)) if this.is_empty() => format!(
            "{who}: not verified on {v}; verified with goalcup on {}. {same}",
            on(&pool)
        ),
        ("verified", _) if here.is_empty() => {
            format!(
                "{who}: verified with goalcup on {}, not on {host}. {same}",
                on(&this)
            )
        }
        ("verified", _) => format!("{who}: verified with goalcup on {}.", on(&this)),
        ("not supported", _) => format!(
            "{name}: not supported. goalcup records its session files and the connections it can see, not its model calls."
        ),
        _ => format!(
            "{who}: not verified. goalcup records what reaches it; goalcup status says if model requests are missing."
        ),
    }
}

pub fn from_file(what: &str, file: &Path) -> String {
    format!("{what} from a file: {} (not verified).", file.display())
}

pub fn harness_home(name: &str, home: &Path) -> String {
    format!("{name}'s home for this run: \"{}\".", home.display())
}

pub fn recording_now(name: &str) -> String {
    format!("{READY_MARK}: {name} opens now.")
}

/// `goalcup upload` and `goalcup seal`, after 5 s waiting for another uploader of the same part.
/// A part is named by its number in the run, as `goalcup status` lists it.
pub fn upload_waits(part: usize) -> String {
    format!(
        "Another goalcup on this computer is sending part {part} now. This waits until it is \
         done. Ctrl-C here is safe: the other one keeps sending."
    )
}

/// `goalcup upload` and `goalcup seal`, once a minute while one chunk is on its way.
pub fn upload_still(part: usize, mins: u64) -> String {
    format!("Part {part}: still sending. This piece has taken {mins} min so far.")
}

/// `goalcup upload` and `goalcup seal`, before the server is asked: the upload waits for the
/// server with no cap of its own, and one chunk may take hours on a slow link. True too when the
/// server already holds the part.
pub fn upload_starts(part: usize) -> String {
    format!(
        "Part {part}: asking the server what it holds, then sending the rest. If the server is not \
         reachable this waits. Ctrl-C is safe: what was not sent stays on this computer and \
         goalcup upload sends it later."
    )
}

/// `goalcup upload` on a sealed part whose recorder still runs: its wrap-up sends the part.
pub fn upload_wraps_up(part: usize) -> String {
    format!(
        "Part {part} has ended, and goalcup is still sending it by itself. Nothing to do. See: \
         goalcup status."
    )
}

/// `goalcup upload`: the outcomes `upload.json` cannot word.
pub fn upload_outcome(out: &Outcome, part: usize, run: &str) -> String {
    let write = format!("Write to {SUPPORT_ADDRESS}.");
    match out {
        Outcome::Done | Outcome::AlreadyThere => "Upload: done. The server holds this part.".into(),
        Outcome::StillRecording => {
            format!(
                "Part {part} is still recording, or its agent is still running and nothing records \
                 it. See: goalcup status. If status says recording is off, run: goalcup recover."
            )
        }
        Outcome::NotClosed => format!(
            "Part {part} could not be closed. Run goalcup upload again; \
             if it fails again write to {SUPPORT_ADDRESS} naming run {run}."
        ),
        Outcome::Local => LOCAL_ONLY.into(),
        Outcome::NoServer => format!(
            "This run's server file or credential is missing, so nothing can be sent. Your record \
             is kept on this computer. {write}"
        ),
        Outcome::Refused(_) => {
            format!("Upload: the server refuses this run. Nothing more is sent. {write}")
        }
        Outcome::Closed { upload_by } => format!(
            "Upload: the server closed this run (it took uploads until {upload_by}). What was \
             not sent stays on this computer."
        ),
        Outcome::Stuck => format!(
            "Upload: stopped. The server's copy and this computer's copy differ. Nothing more is \
             sent. {write}"
        ),
    }
}

// `goalcup continue` (section 3.1).
pub const NOT_STARTED_HERE: &str = "this run was not started on this computer (or its saved \
    approval is gone), so it cannot be continued here.";
pub const STILL_RECORDING: &str = "This part is still recording. To end it, run: goalcup seal";
/// Said before the continue call, which may wait out an outage for up to 15 minutes.
pub const ASKING_SERVER: &str = "Asking the server…";
/// After a continue whose server could not be reached or whose answer was lost.
pub const CONTINUE_AGAIN: &str = "Run goalcup continue again.";
pub const TIME_UP: &str = "The run's time is up, so it cannot be continued. Nothing was started. \
    To send anything the server does not hold yet, run: goalcup upload";
pub const ELSEWHERE: &str = "The server says the last part of this run is not the one on this \
    computer, so the run was continued somewhere else. Nothing was started.";

pub fn harness_running(name: &str, sealed: bool) -> String {
    if sealed {
        return format!(
            "{name} from the last part is still running, with nothing recording it. End {name} \
             first, then run: goalcup continue"
        );
    }
    format!(
        "{name} from the last part is still running. To record it again, run: goalcup recover. \
         To start a new part instead, end {name} first."
    )
}

pub fn not_closed(run: &str, part: usize, kind: std::io::ErrorKind) -> String {
    format!(
        "goalcup could not close part {part} of run {run} ({kind}), so nothing was started. Write \
         to {SUPPORT_ADDRESS}, naming run {run}."
    )
}

pub fn file_changed(file: &str, id: &str) -> String {
    format!(
        "\"{file}\" no longer holds connector {id}, which this run's first part used. \
         Put the file back as it was, then run this again."
    )
}

pub fn wrong_folder(run: &str, folder: &str) -> String {
    format!(
        "Run {run} was started in \"{folder}\". Run goalcup continue there. To continue a \
         different run, add its id: goalcup continue <run>"
    )
}

pub fn updated(name: &str, from: &str, to: &str) -> String {
    format!("{name} was updated from {from} to {to} since the last part.")
}

pub fn refused(said: &str) -> String {
    format!(
        "The server did not continue the run: {}. Nothing was started.",
        sentence(said)
    )
}

// `goalcup recover` (section 3.2).
pub const RECOVER_WATCHDOG_ALIVE: &str =
    "goalcup is still running for this part and restarts recording itself. See: goalcup status";
pub const RECOVER_ON: &str = "Recording is on; there is nothing to recover.";
pub const RECOVER_TIME_UP: &str = "Time is up for this run. To close the part, run: goalcup seal";
pub const RECOVER_INSIDE: &str =
    "goalcup recover runs outside your agent. Run it in another terminal.";

pub fn recover_sealed(run: &str) -> String {
    format!(
        "This part has ended, so there is nothing to recover. To go on, run: goalcup continue {run}"
    )
}

pub fn recover_gone(name: &str, run: &str) -> String {
    format!(
        "{name} is not running, so there is nothing to keep recording. To go on, run: goalcup continue {run}"
    )
}

pub fn recover_port(port: u16, key: bool, run: &str) -> String {
    let why = if key {
        "the run certificate key is missing"
    } else {
        "the port is used by another program"
    };
    format!(
        "goalcup cannot reopen recording on port {port}: {why}. Your agent cannot reach the model service until this part ends. To go on, run: goalcup seal, then goalcup continue {run}"
    )
}

pub fn recover_not_started(run: &str, support: &str) -> String {
    format!(
        "goalcup could not restart recording. Your agent still cannot reach the model service. Run goalcup recover once more; if it fails again, run goalcup seal, then goalcup continue {run}, and write to {SUPPORT_ADDRESS}. {support}"
    )
}

pub fn recover_unreadable(support: &str) -> String {
    format!("goalcup could not read what it needs to restart recording. {support}")
}

pub fn recover_support(run: &str, log: &std::path::Path) -> String {
    format!("Name run {run} to {SUPPORT_ADDRESS}. {}.", details_at(log))
}

pub fn recover_late(name: &str, part: usize) -> String {
    format!(
        "goalcup is restarting recording for part {part} of your run with {name}, but it has not said it is ready yet. {name} was not restarted. When {name} exits no message appears in this terminal; goalcup status (or goalcup seal) shows the final counts."
    )
}

pub fn recover_on_again(name: &str, part: usize, span: &str, from: &str, to: &str) -> String {
    format!(
        "Recording is on again for part {part} of your run with {name}, on the same port.\n\
         It was off from about {from} to {to} (about {span}); the exact span is in the record as a gap.\n\
         {name} was not restarted. This part ends when {name} exits or at the deadline, and no message appears in this terminal then.\n\
         The final counts are shown by: goalcup status (or goalcup seal)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(what: &str) -> Value {
        serde_json::json!({"ev": "note", "what": what, "added": true})
    }

    #[test]
    fn the_no_prompts_note_is_known_and_no_loss() {
        let notes = [note("no_prompts_args")];
        assert!(note_lines(&notes, "harness", true).is_empty());
        assert!(note_lines(&notes, "harness", false).is_empty());
    }

    fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn every_note_the_source_writes_is_in_notes() {
        let mut files = Vec::new();
        rs_files(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut seen = 0;
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap();
            for part in src.split("\"what\":").skip(1) {
                let Some(rest) = part.trim_start().strip_prefix('"') else {
                    continue;
                };
                let what = rest.split('"').next().unwrap();
                seen += 1;
                assert!(
                    goalcup_format::NOTES.contains(&what),
                    "{what} in {f:?} is not in NOTES"
                );
            }
        }
        assert!(seen > 10);
    }

    #[test]
    fn newcomer_messages_point_to_setup_and_practice() {
        assert!(NO_RUN_YET.starts_with("There is no run on this computer yet."));
        assert!(NO_RUN_YET.contains("goalcup setup"));
        assert!(NO_RUN_YET.contains("goalcup start --practice"));
        assert!(NEEDS_REPO.contains("--repo <owner>/<name>"));
        assert!(NEEDS_REPO.contains("goalcup start --practice"));
        assert!(!NO_OPEN_RUN_TIME_LEFT.contains("goalcup status"));
    }

    #[test]
    fn the_request_count_says_requests_to_model_hosts() {
        let hosts = [("models.example", 3)];
        assert_eq!(
            written_line(3, &hosts, 3, 0),
            "Written in this part: 3 requests to model hosts (models.example 3)."
        );
        assert!(
            written_line(1, &hosts, 1, 0)
                .starts_with("Written in this part: 1 request to model hosts")
        );
        assert_eq!(
            requests_written(3, &hosts),
            "3 requests to model hosts written: models.example 3."
        );
        assert!(requests_written(1, &hosts).starts_with("1 request to model hosts written:"));
    }

    #[test]
    fn not_masked_counts_and_grammar() {
        assert_eq!(not_masked(0), None);
        assert_eq!(
            not_masked(1).as_deref(),
            Some("1 key value was not added to masking.")
        );
        assert_eq!(
            not_masked(3).as_deref(),
            Some("3 key values were not added to masking.")
        );
    }

    #[test]
    fn masking_text_names_known_key_values() {
        let t = masking(None);
        assert!(t.contains("values of known keys"));
        assert!(t.contains("held in memory only"));
    }
}
