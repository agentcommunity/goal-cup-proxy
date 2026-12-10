//! `goalcup upload [PART]` (PRD-10 section 1): send what the server does not hold yet, through
//! `upload::manual::run` (PRD-06 section 9). A part named is sent alone; a run named, or none (the
//! newest run), sends every part of the run in order. The words are `upload.json`'s own lines
//! (`text::upload_line`), said as the upload goes, plus the few cases that file cannot say. The run
//! credential is not read here.

use std::process::ExitCode;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use super::text::Sends;
use super::{Found, fail, find, home, text};
use crate::pipeline::Status;
use crate::pipeline::status::Mode;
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

/// How long the send loop is quiet before "still sending" is said, and between two of them.
const STILL: Duration = Duration::from_secs(60);

/// When the send loop last said its state (`Said::Now`), and when "still sending" was last said.
/// The loop is quiet for a minute only while one chunk is on its way.
#[derive(Default)]
struct Quiet {
    heard: Option<Instant>,
    said: Option<Instant>,
}

impl Quiet {
    /// The time the chunk on its way has taken, when a "still sending" line is due at `now`; a
    /// yes takes it as said.
    fn due(&mut self, now: Instant) -> Option<Duration> {
        let heard = self.heard?;
        let last = self.said.map_or(heard, |s| s.max(heard));
        (now.saturating_duration_since(last) >= STILL).then(|| {
            self.said = Some(now);
            now.saturating_duration_since(heard)
        })
    }
}

/// Sends part `entry` of `found`'s run and prints what happens: that another goalcup sends it,
/// that this one asks the server, the `Upload:` line while the upload is not at its last word
/// (paced as the wrap-up's lines are), once a minute that a chunk is still on its way, then the
/// outcome.
pub fn send_part(found: &Found, entry: &str) -> Outcome {
    let (dir, part) = (found.run_dir.join(entry), found.part_no(entry));
    let keep = super::var("GOALCUP_KEEP_PARTS").is_some_and(|v| v == "1");
    let mut pace = super::finish::Pace::new(None);
    let quiet = &Mutex::new(Quiet::default());
    let hears = |heard| quiet.lock().unwrap_or_else(PoisonError::into_inner).heard = heard;
    let mut says = |said: Said<'_>| match said {
        Said::Waits => println!("{}", text::upload_waits(part)),
        Said::Starts => println!("{}", text::upload_starts(part)),
        Said::Down(u) | Said::Now(u) => {
            hears(matches!(said, Said::Now(_)).then(Instant::now));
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
                println!("{}", text::upload_line(u, super::now(), Sends::Command));
            }
        }
    };
    // The loop says nothing while a chunk is on its way, which may be hours: a second thread
    // says that it still sends. It ends when `stop` is dropped.
    let (stop, stopped) = mpsc::channel::<()>();
    let out = std::thread::scope(|s| {
        s.spawn(move || {
            let tick = Duration::from_secs(1);
            while stopped.recv_timeout(tick) == Err(mpsc::RecvTimeoutError::Timeout) {
                let mut quiet = quiet.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(taken) = quiet.due(Instant::now()) {
                    println!("{}", text::upload_still(part, taken.as_secs() / 60));
                }
            }
        });
        let out = send(&dir, &found.run_dir, (&found.run, entry), keep, &mut says);
        drop(stop);
        out
    });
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
    // A sealed part whose recorder still holds `rec/lock` is in its wrap-up.
    let sealed = || {
        super::read_json::<Status>(&super::status_json(dir)).is_some_and(|s| s.mode == Mode::Sealed)
    };
    match state::read(dir) {
        Some(u) if said => text::upload_line(&u, super::now(), Sends::Nobody),
        _ if matches!(out, Outcome::StillRecording) && sealed() => text::upload_wraps_up(part),
        _ => text::upload_outcome(out, part, run),
    }
}

#[cfg(test)]
mod tests {
    use super::{Quiet, STILL};
    use std::time::{Duration, Instant};

    /// "Still sending" is due a minute after the send loop last spoke and each minute after,
    /// with the whole time of the chunk; never before the loop spoke, and not once it speaks again.
    #[test]
    fn still_sending_is_due_each_minute_the_loop_is_quiet() {
        let (t0, s) = (Instant::now(), Duration::from_secs);
        let mut q = Quiet::default();
        assert_eq!(q.due(t0 + s(600)), None, "the loop has not started");
        q.heard = Some(t0);
        assert_eq!(q.due(t0 + STILL - s(1)), None);
        assert_eq!(q.due(t0 + STILL), Some(STILL));
        assert_eq!(q.due(t0 + STILL + s(59)), None, "one a minute");
        assert_eq!(q.due(t0 + 2 * STILL), Some(2 * STILL));
        q.heard = Some(t0 + 2 * STILL + s(5));
        assert_eq!(q.due(t0 + 3 * STILL), None, "the loop spoke 55 s ago");
        q.heard = None;
        assert_eq!(
            q.due(t0 + s(3600)),
            None,
            "the server is down: the loop is not sending"
        );
    }
}
