//! `goalcup upload [PART]` (PRD-10 section 1): send what the server does not hold yet, through
//! `upload::manual::run` (PRD-06 section 9). A part named is sent alone; a run named, or none (the
//! newest run), sends every part of the run in order. The words are `upload.json`'s own lines
//! (`text::upload_line`), said as the upload goes, plus the few cases that file cannot say. The run
//! credential is not read here.

use std::process::ExitCode;

use super::{Found, fail, find, home, text};
use crate::upload::manual::{Outcome, Said, run as send};
use crate::upload::state::{self, State};

/// 0 when every part is on the server (or sends itself, or this run has no server), 1 otherwise.
pub fn run(part: Option<String>) -> ExitCode {
    let home = match home() {
        Ok(h) => h,
        Err(t) => return fail(t),
    };
    let Some(found) = find(&home, part.as_deref()) else {
        let line = part.map_or_else(|| text::NO_RUN_YET.to_owned(), |p| text::no_such_part(&p));
        return fail(&line);
    };
    let alone = part.as_deref().is_some_and(|p| !p.starts_with('r'));
    let parts = if alone {
        vec![found.entry.clone()]
    } else {
        found.entries.clone()
    };
    let mut worst = ExitCode::SUCCESS;
    for entry in parts {
        let out = send_part(&found, &entry);
        if !matches!(
            out,
            Outcome::Done | Outcome::AlreadyThere | Outcome::StillRecording | Outcome::Local
        ) {
            worst = ExitCode::from(1);
        }
    }
    worst
}

/// Sends part `entry` of `found`'s run and prints what happens: that another goalcup sends it,
/// that this one asks the server, the `Upload:` line while the upload is not at its last word
/// (paced as the wrap-up's lines are), then the outcome.
pub fn send_part(found: &Found, entry: &str) -> Outcome {
    let (dir, part) = (found.run_dir.join(entry), found.part_no(entry));
    let keep = super::var("GOALCUP_KEEP_PARTS").is_some_and(|v| v == "1");
    let mut pace = super::finish::Pace::new(None);
    let mut says = |said: Said<'_>| match said {
        Said::Waits => println!("{}", text::upload_waits(part)),
        Said::Starts => println!("{}", text::upload_starts(part)),
        Said::Now(u) => {
            // `waiting` with no error is the state before the first answer, not an outage. The
            // last word is the outcome's line; `caught_up` is a moment before it.
            let goes = match u.state {
                State::Sending | State::Refused => true,
                State::Waiting => u.last_error.is_some(),
                State::Local | State::CaughtUp | State::Stuck | State::Done | State::Closed => {
                    false
                }
            };
            if goes && pace.due(u) {
                println!("{}", text::upload_line(u, super::now(), false));
            }
        }
    };
    let out = send(&dir, &found.run_dir, (&found.run, entry), keep, &mut says);
    println!("{}", outcome_line(&dir, &out, part, &found.run));
    out
}

/// The words for one part's outcome: `upload.json`'s own line when the outcome changes it, else
/// the few cases that file cannot say.
fn outcome_line(dir: &std::path::Path, out: &Outcome, part: usize, run: &str) -> String {
    let said = !matches!(
        out,
        Outcome::StillRecording | Outcome::NotClosed | Outcome::Local | Outcome::NoServer
    );
    match state::read(dir) {
        Some(u) if said => text::upload_line(&u, super::now(), true),
        _ => text::upload_outcome(out, part, run),
    }
}
