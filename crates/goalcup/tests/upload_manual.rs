//! PRD-06 "Automated tests", `upload_manual.rs` (section 9, `goalcup upload`): it gives up on 401,
//! 404, 410 and `stuck` with that reason, and on a 401 past `upload_by` says the run is closed; it
//! refuses while a recorder holds `rec/lock` and never holds `rec/lock` after it returns; the final
//! heartbeat carries the counts of `counts.jsonl`; a dead entry (no seal anywhere, no recorder) is
//! closed with the `recovered` seal and sent whole, and is left alone while a recorder holds
//! `rec/lock`, its watchdog lives, or its harness lives (U8; that entry is `goalcup recover`'s); a
//! sealed entry with bytes left ends sealed with the server holding `cat rec-*.gcr.zst` and the
//! parts pruned; an entry the position already calls sealed is not sent again, and is pruned even
//! with `upload.json` lost.

mod common;

use bytes::Bytes;
use common::recorder::{entry_dir, real, wait_settled};
use common::records::{BOOT_ID, ENTRY, at};
use common::worker::{CREDENTIAL, FakeWorker, Inject, RUN_ID, Route};
use goalcup::cli;
use goalcup::pipeline::status::{HarnessStatus, Mode, SealStatus};
use goalcup::pipeline::{EndReason, OpenFlags, Status, StreamKind};
use goalcup::upload::manual::{Outcome, Said};
use goalcup::upload::state::{self, Final, State};
use goalcup::watchdog::SealReason;
use goalcup_format::read::{Item, open_dir, part_files};
use goalcup_format::{PartOptions, PartWriter, Record, hex};
use serde_json::json;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// A sealed entry of several parts in `run`, with its `counts.jsonl`, `status.json`, `rec/lock`,
/// and the run's `server.json` naming `fake` with `deadline`. Returns the entry folder and the
/// bytes of `cat rec-*.gcr.zst`.
fn sealed(run: &Path, fake: &FakeWorker, deadline: &str) -> (PathBuf, Vec<u8>) {
    entry(run, fake, deadline, true)
}

/// As [`sealed`], or with `seal` false a dead entry: no seal, the writer dropped after its last
/// LINK, a `status.json` that is not sealed and an unheld `rec/lock`.
fn entry(run: &Path, fake: &FakeWorker, deadline: &str, seal: bool) -> (PathBuf, Vec<u8>) {
    let entry = run.join(ENTRY);
    let rec = entry.join("rec");
    fs::create_dir_all(&rec).unwrap();
    let opts = PartOptions {
        window_log: 20,
        rotate_at: 4096,
        rotate_after_ns: u64::MAX,
    };
    let mut w = PartWriter::open(&rec, opts, ENTRY, BOOT_ID, at(0)).unwrap();
    let mut last = 0;
    for n in 1..=6u64 {
        // Bytes that do not compress, so the parts rotate.
        let mut x = n.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let noise: Vec<u8> = (0..400)
            .flat_map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x.to_le_bytes()
            })
            .collect();
        let json = format!(r#"{{"ev":"x","n":"{}"}}"#, hex(&noise)).into_bytes();
        w.write(&Record::Event {
            t: at(n).mono_ns,
            json,
        })
        .unwrap();
        last = w.link(at(n)).unwrap().seq;
        // Not after the last LINK, so the last part holds index lines.
        if n < 6 {
            w.rotate_if_due(at(n)).unwrap();
        }
    }
    // A dead boot's line is at its last LINK, which its recovery frame takes.
    let seq = match seal {
        true => {
            w.seal(at(7)).unwrap();
            1
        }
        false => {
            drop(w);
            last
        }
    };
    // The boot's totals as `counts.jsonl` keeps them; the part files hold no COUNT event.
    let count =
        json!({"seq": seq, "count": {"ev": "count", "boot": 0, "http_post": 42}, "spans": 0});
    fs::write(entry.join("counts.jsonl"), format!("{count}\n")).unwrap();
    let status = match seal {
        true => Status {
            mode: Mode::Sealed,
            seal: Some(SealStatus {
                reason: SealReason::HarnessExit,
                workspace_head: None,
            }),
            ..Status::default()
        },
        false => Status::default(),
    };
    fs::write(
        cli::status_json(&entry),
        serde_json::to_vec(&status).unwrap(),
    )
    .unwrap();
    File::create(rec.join("lock")).unwrap();
    serve(run, fake, deadline);
    let all = part_files(&rec)
        .unwrap()
        .iter()
        .flat_map(|p| fs::read(p).unwrap())
        .collect();
    (entry, all)
}

/// The run's `server.json` naming `fake` with `deadline`, and its credential.
fn serve(run: &Path, fake: &FakeWorker, deadline: &str) {
    let server = json!({"v": 1, "server": fake.url(), "run": RUN_ID, "mode": "test",
        "deadline": deadline, "repo": null, "hosts_file": null, "entries": [],
        "connector": {"id": "c", "name": "c", "source": "builtin"}});
    fs::write(cli::server_json(run), server.to_string()).unwrap();
    fs::write(cli::credential(run), CREDENTIAL).unwrap();
}

/// Far in the future, so the tail window (deadline + 24 h) is still open on the real clock.
const DEADLINE: &str = "2099-11-07T10:00:00Z";

fn upload(run: &Path, entry: &Path, keep: bool) -> Outcome {
    upload_as(run, entry, ENTRY, keep)
}

/// As [`upload`], for the entry whose id is `id`.
fn upload_as(run: &Path, entry: &Path, id: &str, keep: bool) -> Outcome {
    let (run_dir, entry, id) = (run.to_path_buf(), entry.to_path_buf(), id.to_owned());
    common::within(common::HANG, move || {
        goalcup::upload::manual::run(&entry, &run_dir, (RUN_ID, &id), keep, &mut |_| ())
    })
}

#[test]
fn a_sealed_entry_goes_whole_is_pruned_and_is_not_sent_again() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, all) = sealed(dir.path(), &fake, DEADLINE);
    assert!(part_files(&entry.join("rec")).unwrap().len() >= 3);
    assert_eq!(upload(dir.path(), &entry, false), Outcome::Done);
    assert_eq!(
        fake.stream(ENTRY),
        all,
        "the server holds cat rec-*.gcr.zst"
    );
    assert_eq!(state::read(&entry).unwrap().final_, Final::Sealed);
    assert!(part_files(&entry.join("rec")).unwrap().is_empty(), "pruned");
    assert!(entry.join("counts.jsonl").exists());
    let beats = fake.heartbeats();
    let last = beats.last().unwrap();
    assert_eq!(last["final"], true);
    assert_eq!(last["counts"]["http_post"], 42, "counts from counts.jsonl");
    assert_eq!(last["model_requests"], 42);
    // `rec/lock` is free once it returns.
    File::open(entry.join("rec/lock"))
        .unwrap()
        .try_lock()
        .unwrap();

    let (chunks, heartbeats) = (fake.chunks().len(), beats.len());
    assert_eq!(upload(dir.path(), &entry, false), Outcome::AlreadyThere);
    assert_eq!(fake.chunks().len(), chunks, "no PUT");
    assert_eq!(fake.heartbeats().len(), heartbeats);
}

#[test]
fn it_gives_up_on_401_404_410_and_says_a_closed_run_after_upload_by() {
    for (status, deadline, want) in [
        (401, DEADLINE, Outcome::Refused(401)),
        (404, DEADLINE, Outcome::Refused(404)),
        (410, DEADLINE, Outcome::Refused(410)),
        (
            401,
            "2020-01-01T00:00:00Z",
            Outcome::Closed {
                upload_by: "2020-01-02T00:00:00Z".into(),
            },
        ),
    ] {
        let fake = FakeWorker::start();
        let dir = tempfile::tempdir().unwrap();
        let (entry, _) = sealed(dir.path(), &fake, deadline);
        let answer = Some((status, json!({"error": "refused"})));
        fake.inject(
            Route::Position,
            Inject {
                answer,
                ..Inject::default()
            },
        );
        assert_eq!(upload(dir.path(), &entry, false), want);
        assert!(fake.chunks().is_empty());
        assert!(
            part_files(&entry.join("rec")).unwrap().len() > 1,
            "nothing pruned"
        );
    }
}

#[test]
fn it_gives_up_when_the_copies_disagree() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = sealed(dir.path(), &fake, DEADLINE);
    let far = json!({"offset": 1u64 << 40, "next_seq": 9, "head": "ab".repeat(32)});
    for _ in 0..2 {
        let answer = Some((200, far.clone()));
        fake.inject(
            Route::Position,
            Inject {
                answer,
                ..Inject::default()
            },
        );
    }
    assert_eq!(upload(dir.path(), &entry, false), Outcome::Stuck);
    assert!(fake.chunks().is_empty());
}

#[test]
fn it_refuses_while_a_recorder_holds_rec_lock() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = sealed(dir.path(), &fake, DEADLINE);
    let held = File::open(entry.join("rec/lock")).unwrap();
    held.try_lock().unwrap();
    // A live recorder's upload thread holds `upload.lock` for its whole life.
    let uploading = state::lock_upload(&entry).unwrap();
    assert_eq!(upload(dir.path(), &entry, false), Outcome::StillRecording);
    drop(uploading);
    assert!(fake.chunks().is_empty() && fake.heartbeats().is_empty());
}

/// Another uploader holds `upload.lock` and no recorder runs: the wait is said once, and the
/// upload goes on when the lock is let go.
#[test]
fn it_says_once_that_it_waits_for_another_uploader() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = sealed(dir.path(), &fake, DEADLINE);
    let other = state::lock_upload(&entry).unwrap();
    let (said, heard) = std::sync::mpsc::channel();
    let (run_dir, e) = (dir.path().to_path_buf(), entry.clone());
    let sending = std::thread::spawn(move || {
        let mut says = |s: Said<'_>| {
            if matches!(s, Said::Waits) {
                said.send(()).unwrap();
            }
        };
        goalcup::upload::manual::run(&e, &run_dir, (RUN_ID, ENTRY), false, &mut says)
    });
    assert!(heard.recv_timeout(common::HANG).is_ok(), "the wait is said");
    assert!(fake.chunks().is_empty(), "nothing is sent while it waits");
    drop(other);
    assert_eq!(sending.join().unwrap(), Outcome::Done);
    assert!(heard.try_recv().is_err(), "said once");
}

/// The caller hears that the server is asked, then a server that does not answer as `waiting`
/// with its error, then the state after a chunk. `upload.json` never holds the failed read of
/// the position.
#[test]
fn it_says_that_it_starts_then_a_failed_position_then_the_state() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = sealed(dir.path(), &fake, DEADLINE);
    let down = Inject {
        answer: Some((503, json!({"error": "down"}))),
        retry_after: Some(1),
        ..Inject::default()
    };
    fake.inject(Route::Position, down);
    let (run_dir, e) = (dir.path().to_path_buf(), entry.clone());
    let (out, mut heard) = common::within(common::HANG, move || {
        let mut heard = Vec::new();
        let mut says = |s: Said<'_>| {
            heard.push(match s {
                Said::Waits => "waits",
                Said::Starts => "starts",
                Said::Down(u) if u.state == State::Waiting && u.last_error.is_some() => "down",
                Said::Down(_) => "other",
                Said::Now(u) if u.state == State::Sending => "sending",
                // Before the first answer is taken: `waiting` with no error.
                Said::Now(u) if u.state == State::Waiting => "idle",
                Said::Now(_) => "other",
            });
        };
        let out = goalcup::upload::manual::run(&e, &run_dir, (RUN_ID, ENTRY), false, &mut says);
        (out, heard)
    });
    assert_eq!(out, Outcome::Done);
    heard.dedup();
    assert_eq!(heard[..2], ["starts", "down"], "{heard:?}");
    let after: Vec<_> = heard[2..].iter().filter(|h| **h != "idle").collect();
    assert_eq!(after.first(), Some(&&"sending"), "{heard:?}");
    assert!(
        !heard[2..].contains(&"down") && !heard.contains(&"waits"),
        "{heard:?}"
    );
    assert!(state::read(&entry).unwrap().last_error.is_none());
}

fn parts(entry: &Path) -> Vec<Vec<u8>> {
    let rec = part_files(&entry.join("rec")).unwrap();
    rec.iter().map(|p| fs::read(p).unwrap()).collect()
}

/// U8: a dead entry is closed with the `recovered` seal under `upload.lock`, its final heartbeat
/// goes first and says `gaps` with the counts of `counts.jsonl`, and it is sent whole.
#[test]
fn a_dead_entry_is_closed_recovered_and_sent_whole() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = entry(dir.path(), &fake, DEADLINE, false);
    assert!(part_files(&entry.join("rec")).unwrap().len() >= 3);
    assert_eq!(upload(dir.path(), &entry, true), Outcome::Done);
    let status: Status =
        serde_json::from_slice(&fs::read(cli::status_json(&entry)).unwrap()).unwrap();
    assert_eq!(status.mode, Mode::Sealed);
    assert_eq!(status.seal.unwrap().reason, SealReason::Recovered);
    let beats = fake.heartbeats();
    assert_eq!(beats[0]["final"], true);
    assert_eq!(beats[0]["recording"], "gaps");
    assert_eq!(
        beats[0]["counts"]["http_post"], 42,
        "counts from counts.jsonl"
    );
    assert_eq!(beats[0]["model_requests"], 42);
    assert_eq!(state::read(&entry).unwrap().final_, Final::Sealed);
    assert_eq!(
        fake.stream(ENTRY),
        parts(&entry).concat(),
        "cat rec-*.gcr.zst"
    );
}

/// A dead entry while a recorder holds `rec/lock`: nothing is sent and no recovery frame written.
#[test]
fn a_dead_entry_a_recorder_holds_is_left_alone() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = entry(dir.path(), &fake, DEADLINE, false);
    let before = parts(&entry);
    let held = File::open(entry.join("rec/lock")).unwrap();
    held.try_lock().unwrap();
    assert_eq!(upload(dir.path(), &entry, false), Outcome::StillRecording);
    assert!(fake.chunks().is_empty() && fake.heartbeats().is_empty());
    assert_eq!(parts(&entry), before, "no part file changed");
}

/// A dead entry whose watchdog lives: `rec/lock` is unheld between boots, and the next boot would
/// record into it. Nothing is closed or sent, and no part file changes.
#[test]
fn a_dead_entry_whose_watchdog_lives_is_left_alone() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = entry(dir.path(), &fake, DEADLINE, false);
    let pid = std::process::id();
    let start_id = cli::proc_start_id(pid).unwrap();
    fs::write(
        entry.join("rec/watchdog.pid"),
        format!("{pid} {start_id}\n"),
    )
    .unwrap();
    assert!(cli::watchdog_alive(&entry));
    let (before, status) = (parts(&entry), fs::read(cli::status_json(&entry)).unwrap());
    assert_eq!(upload(dir.path(), &entry, false), Outcome::StillRecording);
    assert!(fake.chunks().is_empty() && fake.heartbeats().is_empty());
    assert_eq!(parts(&entry), before, "no part file changed");
    assert_eq!(fs::read(cli::status_json(&entry)).unwrap(), status);
}

/// U8 on what a killed recorder leaves: a real recorder's entry folder copied while its frame is
/// open past the last LINK, unsealed. It is closed `recovered` and sent whole, and the final
/// heartbeat carries every request it wrote.
#[test]
fn a_killed_recorders_entry_is_closed_and_sent_whole() {
    const CALLS: u64 = 3;
    let (fake, dir, entry, id) = killed(CALLS);
    assert_eq!(upload_as(dir.path(), &entry, &id, true), Outcome::Done);
    let status: Status =
        serde_json::from_slice(&fs::read(cli::status_json(&entry)).unwrap()).unwrap();
    assert_eq!(status.seal.unwrap().reason, SealReason::Recovered);
    let beats = fake.heartbeats();
    assert_eq!(beats[0]["final"], true);
    assert_eq!(beats[0]["counts"]["http_post"], CALLS);
    assert_eq!(beats[0]["model_requests"], CALLS);
    assert_eq!(
        fake.stream(&id),
        parts(&entry).concat(),
        "cat rec-*.gcr.zst"
    );
}

/// A killed recorder and watchdog whose harness still runs, with no `watchdog.pid`: the entry is
/// `goalcup recover`'s (ledger R3b), so it is neither closed nor sent and stays unsealed.
#[test]
fn a_dead_entry_whose_harness_lives_is_left_for_recover() {
    let (fake, dir, entry, id) = killed(1);
    let _ = fs::remove_file(entry.join("rec/watchdog.pid"));
    let path = cli::status_json(&entry);
    let mut status = cli::read_json::<Status>(&path).unwrap_or_default();
    let pid = std::process::id();
    status.harness = Some(HarnessStatus {
        pid,
        started: "2026-11-01T00:00:00Z".into(),
        start_id: cli::proc_start_id(pid).unwrap(),
        exit: None,
    });
    status.mode = Mode::default();
    status.seal = None;
    fs::write(&path, serde_json::to_vec(&status).unwrap()).unwrap();
    let (before, bytes) = (parts(&entry), fs::read(&path).unwrap());
    assert_eq!(
        upload_as(dir.path(), &entry, &id, false),
        Outcome::StillRecording
    );
    assert!(fake.chunks().is_empty() && fake.heartbeats().is_empty());
    assert_eq!(parts(&entry), before, "no part file changed");
    assert_eq!(fs::read(&path).unwrap(), bytes, "not sealed");
}

/// What a killed recorder leaves: a real recorder's entry folder, after `calls` model requests,
/// copied into a served run while its frame is open past the last LINK. Gives the fake server, the
/// run folder, the entry folder and the entry id its first PART carries.
fn killed(calls: u64) -> (FakeWorker, tempfile::TempDir, PathBuf, String) {
    let live = entry_dir();
    let rec = real(live.path());
    for _ in 0..calls {
        let flags = OpenFlags::POST | OpenFlags::DECRYPTED;
        let mut h = rec.open(StreamKind::HttpReq, 0, 0, 0, flags, json!({}));
        h.data(rec.now(), Bytes::from_static(b"{\"model\":\"m\"}"));
        h.end(rec.now(), EndReason::Complete, None);
    }
    wait_settled(&rec, move |c| c.http_post >= calls);
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let id = first_entry_id(&live.path().join("rec"));
    let entry = dir.path().join(&id);
    copy(live.path(), &entry);
    serve(dir.path(), &fake, DEADLINE);
    (fake, dir, entry, id)
}

/// The entry id a recorder wrote into the first PART of `rec`.
fn first_entry_id(rec: &Path) -> String {
    let first = open_dir(rec).unwrap().next();
    match first {
        Some(Ok(Item {
            rec: Record::Part { entry, .. },
            ..
        })) => entry,
        other => panic!("the first record is a PART: {other:?}"),
    }
}

/// Copies the files of `from` into `to`, skipping temp files a live writer may rename away.
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        } else if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &to.join(&name));
        } else {
            fs::copy(e.path(), to.join(&name)).unwrap();
        }
    }
}

/// `upload.json` is a cache: with it lost, an entry the server holds sealed is confirmed from the
/// position matched to the seal LINK and pruned, and a second run finds nothing left.
#[test]
fn an_entry_already_on_the_server_is_pruned_without_upload_json() {
    let fake = FakeWorker::start();
    let dir = tempfile::tempdir().unwrap();
    let (entry, _) = sealed(dir.path(), &fake, DEADLINE);
    assert_eq!(upload(dir.path(), &entry, true), Outcome::Done);
    assert!(!part_files(&entry.join("rec")).unwrap().is_empty(), "kept");
    fs::remove_file(entry.join(state::FILE)).unwrap();
    let chunks = fake.chunks().len();
    assert_eq!(upload(dir.path(), &entry, false), Outcome::AlreadyThere);
    assert!(part_files(&entry.join("rec")).unwrap().is_empty(), "pruned");
    assert_eq!(fake.chunks().len(), chunks, "no PUT");
    let j = state::read(&entry).unwrap();
    assert_eq!(j.final_, Final::Sealed);
    assert!(j.pruned.parts > 0 && j.confirmed.is_some());
    assert_eq!(upload(dir.path(), &entry, false), Outcome::AlreadyThere);
    // Every part pruned and `upload.json` lost again: the server's sealed position decides.
    fs::remove_file(entry.join(state::FILE)).unwrap();
    assert_eq!(upload(dir.path(), &entry, false), Outcome::AlreadyThere);
    assert_eq!(fake.chunks().len(), chunks, "no PUT");
}
