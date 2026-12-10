//! PRD-06 "Automated tests", `upload_resume.rs` (lessons L-S1, L-S5), against PRD-14's fake Worker
//! and real `PartWriter` output: a committed chunk whose answer is lost is not stored twice; a 409
//! re-reads and moves only to a position a local index line confirms, and any other position is
//! `stuck`; an offset in a pruned range is `stuck`; with no live writer nothing past the file is
//! sent; a 409 with no move backs off; `503 awaiting_final` waits for the final and is then
//! retried at once; a Worker failing every other PUT never makes a wait above 4 s; a PUT that breaks
//! in transit is followed by a smaller chunk, which grows back only after quick PUTs of chunks that
//! fill the cut, and a status does not shrink it; a panic in an uploader thread is caught by the
//! threads' guard, which no scripted answer can reach, so the case drives the guard itself.

mod common;

use common::records::{BOOT_ID, ENTRY, at};
use common::worker::{CREDENTIAL, FakeWorker, Inject, RUN_ID, Route};
use goalcup::pipeline::Mono;
use goalcup::upload::chunk::{self, Bound, Cut};
use goalcup::upload::client::{RunPosition, ServerClient, Token};
use goalcup::upload::guard;
use goalcup::upload::policy::{Class, Policy};
use goalcup::upload::send::{Sender, Step};
use goalcup::upload::state::{Final, State, UploadJson};
use goalcup_format::read::{part_files, read_index};
use goalcup_format::{
    Durable, IndexLine, PartOptions, PartWriter, Record, hex, index_name, part_name,
};
use serde_json::json;
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use std::{fs, mem, thread};

const S: u64 = 1_000_000_000;

struct Rig {
    _dir: tempfile::TempDir,
    rec: PathBuf,
    fake: FakeWorker,
    client: ServerClient,
    s: Sender,
    j: Mutex<UploadJson>,
    t: Cell<u64>,
    /// How far the clock moves at each read.
    pace: u64,
}

/// An entry of `links` flushes of 6,400 raw bytes, rotating at `rotate_at` raw bytes.
fn rig(rotate_at: u64, links: u64) -> (Rig, PartWriter, Durable) {
    let dir = tempfile::tempdir().unwrap();
    let rec = dir.path().join("rec");
    fs::create_dir(&rec).unwrap();
    let opts = PartOptions {
        window_log: 20,
        rotate_at,
        rotate_after_ns: u64::MAX,
    };
    let mut w = PartWriter::open(&rec, opts, ENTRY, BOOT_ID, at(0)).unwrap();
    for n in 1..=links {
        let json = format!(r#"{{"n":"{}"}}"#, hex(&n.to_le_bytes()).repeat(400)).into_bytes();
        w.write(&Record::Event {
            t: at(n).mono_ns,
            json,
        })
        .unwrap();
        w.link(at(n)).unwrap();
        w.rotate_if_due(at(n)).unwrap();
    }
    let d = w.sync().unwrap().unwrap();
    let fake = FakeWorker::start();
    let client = ServerClient::new(&fake.url(), Some(Token::new(CREDENTIAL)));
    let p = Policy {
        spread_first: false,
        ..Policy::default()
    };
    let s = Sender::new(&p, client.clone(), RUN_ID, ENTRY, dir.path());
    let j = Mutex::new(UploadJson::new(RUN_ID.into(), ENTRY.into()));
    (
        Rig {
            _dir: dir,
            rec,
            fake,
            client,
            s,
            j,
            t: Cell::new(1000 * S),
            pace: 0,
        },
        w,
        d,
    )
}

impl Rig {
    fn tick(&mut self, b: &Bound) -> Step {
        let (t, pace) = (&self.t, self.pace);
        let clock = || {
            t.set(t.get() + pace);
            Mono(t.get())
        };
        self.s.tick(&clock, b, false, &self.j)
    }
    /// Ticks until the entry is caught up, moving the clock to each `next_try`.
    fn finish(&mut self, b: &Bound) {
        for _ in 0..200 {
            while self.tick(b) == Step::Again {}
            if self.j().state == State::CaughtUp {
                return;
            }
            let (now, next) = (self.t.get(), self.s.backoff.next_try);
            self.t
                .set(next.filter(|m| m.0 > now).map_or(now + S, |m| m.0));
        }
        panic!("never caught up: {:?}", self.j());
    }
    fn j(&self) -> UploadJson {
        self.j.lock().unwrap().clone()
    }
    fn lines(&self, part: u64) -> Vec<IndexLine> {
        read_index(&self.rec.join(index_name(part))).unwrap()
    }
    /// Every part file on disk, joined.
    fn cat(&self) -> Vec<u8> {
        let parts = part_files(&self.rec).unwrap();
        parts.iter().flat_map(|p| fs::read(p).unwrap()).collect()
    }
    /// The stored chunks: every offset once, and the stream equal to `want`.
    fn stored_once(&self, want: &[u8]) {
        let mut offsets: Vec<u64> = self.fake.chunks().iter().map(|c| c.offset).collect();
        let n = offsets.len();
        offsets.dedup();
        assert_eq!(offsets.len(), n, "a chunk was stored twice");
        assert_eq!(self.fake.stream(ENTRY), want);
    }
}

fn answer(status: u16, body: serde_json::Value) -> Inject {
    Inject {
        answer: Some((status, body)),
        ..Inject::default()
    }
}

#[test]
fn a_committed_chunk_whose_answer_is_lost_is_not_stored_twice() {
    let (mut r, w, _) = rig(48 << 10, 30);
    let d = w.seal(at(31)).unwrap();
    let lost = Inject {
        drop_after_commit: true,
        ..Inject::default()
    };
    for i in [lost.clone(), Inject::default(), lost] {
        r.fake.inject(Route::Chunk, i);
    }
    r.finish(&Bound::Durable(d.clone()));
    r.stored_once(&r.cat());
    assert!(r.fake.chunks().len() >= 3, "the test needs several chunks");
    let j = r.j();
    assert_eq!(
        j.confirmed.map(|c| (c.raw, c.seq)),
        Some((d.line.raw_end, d.line.seq))
    );
    assert_eq!(j.sent.chunks, r.fake.chunks().len() as u64);
}

#[test]
fn a_409_moves_only_to_a_position_a_local_line_confirms() {
    let (mut r, _w, d) = rig(u64::MAX, 6);
    let b = Bound::Durable(d);
    assert_eq!(r.tick(&b), Step::Again, "the position read");
    // Another uploader stores the first two links meanwhile.
    let l = r.lines(0)[1];
    let early = Bound::Durable(Durable {
        part: part_name(0),
        index_len: 0,
        line: l,
    });
    let zero: RunPosition = serde_json::from_value(json!({"offset": 0, "next_seq": 0,
        "head": "0".repeat(64)}))
    .unwrap();
    let Cut::Chunk(c) = chunk::cut(&r.rec, &zero, &early, None, chunk::MAX_CHUNK).unwrap() else {
        panic!("no first chunk");
    };
    let h = chunk::headers(ENTRY, &c, chunk::sha256(&c).unwrap());
    r.client
        .put_chunk(RUN_ID, &h, chunk::body(&c).unwrap(), c.c_end - c.c_start)
        .unwrap();
    r.fake
        .inject(Route::Chunk, answer(409, json!({"error": "conflict"})));
    assert_eq!(r.tick(&b), Step::Again, "the 409");
    assert_eq!(r.tick(&b), Step::Again, "the re-read");
    assert_eq!(
        r.j().confirmed.map(|c| (c.raw, c.seq)),
        Some((l.raw_end, l.seq))
    );
    r.finish(&b);
    r.stored_once(&r.cat());
}

/// A re-read at a position no local line holds is `stuck` and sends nothing: inside the local
/// copy, past its end (the server holds bytes the local copy does not), and at its end with
/// another head or another sequence number (a different chain of the same length).
#[test]
fn a_409_re_read_no_local_line_holds_is_stuck() {
    for case in 0..4 {
        let (mut r, _w, d) = rig(u64::MAX, 6);
        let (l, e) = (r.lines(0)[2], d.line);
        let (raw, seq, head) = match case {
            0 => (l.raw_end - 1, l.seq, hex(&l.hash)),
            1 => (e.raw_end + 5000, l.seq, hex(&l.hash)),
            2 => (e.raw_end, e.seq, "ab".repeat(32)),
            _ => (e.raw_end, e.seq + 1, hex(&e.hash)),
        };
        r.fake
            .inject(Route::Chunk, answer(409, json!({"error": "conflict"})));
        let odd = json!({"offset": raw, "next_seq": seq + 1, "head": head});
        r.fake.inject(Route::Position, Inject::default());
        r.fake.inject(Route::Position, answer(200, odd));
        while r.tick(&Bound::Durable(d.clone())) == Step::Again {}
        let j = r.j();
        assert_eq!((j.state, j.confirmed), (State::Stuck, None), "case {case}");
        assert!(j.last_error.is_some(), "case {case}");
        assert!(r.fake.chunks().is_empty());
    }
}

#[test]
fn an_offset_in_a_pruned_range_is_stuck_and_sends_nothing() {
    let (mut r, _w, d) = rig(16 << 10, 12);
    fs::remove_file(r.rec.join(part_name(0))).unwrap();
    let b = Bound::Durable(d);
    for _ in 0..2 {
        while r.tick(&b) == Step::Again {}
        let j = r.j();
        assert_eq!(
            (j.state, j.last_error.map(|e| e.class)),
            (State::Stuck, Some(Class::Stuck))
        );
        assert_eq!(r.tick(&b), Step::Idle, "no re-read before stuck_reread");
        r.t.set(r.t.get() + 121 * S);
    }
    assert!(r.fake.chunks().is_empty());
}

#[test]
fn with_no_live_writer_nothing_past_the_file_is_sent() {
    let (mut r, w, _) = rig(u64::MAX, 6);
    // The writer is gone without its drop, as after a crash: nothing closes the part.
    mem::forget(w);
    let lines = r.lines(0);
    let (last, prev) = (lines[5], lines[4]);
    let part = r.rec.join(part_name(0));
    fs::OpenOptions::new()
        .write(true)
        .open(&part)
        .unwrap()
        .set_len(last.c_end - 1)
        .unwrap();
    r.finish(&Bound::OnDisk);
    let file = fs::read(&part).unwrap();
    r.stored_once(&file[..prev.c_end as usize]);
}

#[test]
fn a_409_with_no_forward_move_backs_off() {
    let (mut r, _w, d) = rig(u64::MAX, 6);
    let b = Bound::Durable(d);
    r.fake
        .inject(Route::Chunk, answer(409, json!({"error": "conflict"})));
    while r.tick(&b) == Step::Again {}
    let j = r.j();
    assert_eq!((j.state, j.failures), (State::Waiting, 1));
    assert!(r.s.backoff.next_try.is_some_and(|t| t.0 > r.t.get()));
    assert_eq!(r.tick(&b), Step::Idle);
    assert!(r.fake.chunks().is_empty());
    r.finish(&b);
    r.stored_once(&r.cat());
}

#[test]
fn awaiting_final_waits_for_the_final_then_retries_at_once() {
    let busy = Inject {
        retry_after: Some(60),
        ..answer(503, json!({"error": "awaiting_final"}))
    };
    // The race: the final is sent while the PUT is in flight, and the answer comes after it.
    let (mut r, _w, d) = rig(u64::MAX, 6);
    let b = Bound::Durable(d);
    r.fake.inject(
        Route::Chunk,
        Inject {
            delay: Some(Duration::from_millis(800)),
            ..busy.clone()
        },
    );
    let (s, jm, t) = (&mut r.s, &r.j, &r.t);
    thread::scope(|sc| {
        sc.spawn(|| {
            thread::sleep(Duration::from_millis(300));
            jm.lock().unwrap().final_ = Final::Sent;
        });
        while s.tick(&|| Mono(t.get()), &b, false, jm) == Step::Again {}
    });
    assert_eq!((r.j().failures, r.s.backoff.next_try), (0, None));
    assert_eq!(r.tick(&b), Step::Again, "retried at once");
    assert_eq!(r.fake.chunks().len(), 1);
    r.finish(&b);
    r.stored_once(&r.cat());

    let (mut r, _w, d) = rig(u64::MAX, 6);
    let b = Bound::Durable(d);
    r.fake.inject(Route::Chunk, busy.clone());
    while r.tick(&b) == Step::Again {}
    r.t.set(r.t.get() + 600 * S);
    assert_eq!(r.tick(&b), Step::Idle, "not retried while no final is sent");
    assert!(r.fake.chunks().is_empty());
    let j = r.j();
    assert_eq!((j.state, j.failures, j.next_try), (State::Waiting, 0, None));
    r.j.lock().unwrap().final_ = Final::Sent;
    // Once the final is sent the same answer is a busy server: retried at once, then it waits on
    // the ordinary backoff, not the 60 s Retry-After.
    r.fake.inject(Route::Chunk, busy);
    assert_eq!(r.tick(&b), Step::Idle);
    assert_eq!((r.j().failures, r.fake.chunks().len()), (1, 0));
    let wait = r.s.backoff.next_try.map(|t| t.0.saturating_sub(r.t.get()));
    assert!(wait.is_some_and(|w| w > 0 && w <= 4 * S), "{wait:?}");
    r.finish(&b);
    r.stored_once(&r.cat());
}

/// Run 1's lag bug: a Worker that fails every other PUT never makes a wait above 4 s, because
/// each stored chunk resets the failures, and every chunk ends stored.
#[test]
fn a_worker_failing_every_other_put_never_waits_above_4_s() {
    let (mut r, w, _) = rig(8 << 10, 24);
    let b = Bound::Durable(w.seal(at(25)).unwrap());
    let parts = part_files(&r.rec).unwrap().len();
    assert!(parts >= 4, "the test needs several chunks");
    for _ in 0..parts {
        r.fake
            .inject(Route::Chunk, answer(503, json!({"error": "unavailable"})));
        r.fake.inject(Route::Chunk, Inject::default());
    }
    for _ in 0..100 {
        while r.tick(&b) == Step::Again {}
        if r.j().state == State::CaughtUp {
            break;
        }
        let next = r.s.backoff.next_try.expect("a wait after a failure").0;
        assert!(next - r.t.get() <= 4 * S, "a wait above 4 s");
        r.t.set(next);
    }
    r.stored_once(&r.cat());
}

/// `last_ok` is the last time the server took bytes: a position read that works between failed
/// chunk PUTs does not move it.
#[test]
fn last_ok_does_not_move_while_no_chunk_is_stored() {
    let (mut r, w, _) = rig(48 << 10, 30);
    let b = Bound::Durable(w.seal(at(31)).unwrap());
    r.fake.inject(Route::Chunk, Inject::default());
    for _ in 0..3 {
        r.fake
            .inject(Route::Chunk, answer(502, json!({"error": "bad_gateway"})));
    }
    // Ticks until `n` failures are counted, moving the clock to each `next_try`.
    let until_failures = |r: &mut Rig, n: u32| {
        for _ in 0..50 {
            if r.j().failures >= n {
                return;
            }
            while r.tick(&b) == Step::Again {}
            let (now, next) = (r.t.get(), r.s.backoff.next_try);
            r.t.set(next.filter(|m| m.0 > now).map_or(now + S, |m| m.0));
        }
        panic!("never failed {n} times: {:?}", r.j());
    };
    until_failures(&mut r, 1);
    assert_eq!(r.fake.chunks().len(), 1, "the first chunk was stored");
    let first = r.j().last_ok;
    assert!(first.is_some(), "a stored chunk sets last_ok");
    // `last_ok` has a resolution of one second.
    thread::sleep(Duration::from_millis(1100));
    until_failures(&mut r, 3);
    assert_eq!(r.fake.chunks().len(), 1, "no other chunk was stored");
    assert_eq!(r.j().last_ok, first);
}

/// First contact with nothing waiting is caught up and sets `last_ok`; an idle tick after it, later
/// in time, leaves `upload.json` as it was, so the file is not rewritten every tick.
#[test]
fn caught_up_sets_last_ok_once_and_an_idle_tick_changes_nothing() {
    let (mut r, _w, d) = rig(u64::MAX, 6);
    let b = Bound::Durable(d);
    r.finish(&b);
    let stored = r.fake.chunks().len();
    let p = Policy {
        spread_first: false,
        ..Policy::default()
    };
    r.s = Sender::new(&p, r.client.clone(), RUN_ID, ENTRY, r._dir.path());
    r.j = Mutex::new(UploadJson::new(RUN_ID.into(), ENTRY.into()));
    while r.tick(&b) == Step::Again {}
    let first = r.j();
    assert_eq!(first.state, State::CaughtUp, "{first:?}");
    assert!(
        first.last_ok.is_some(),
        "the caught-up transition sets last_ok"
    );
    assert_eq!(r.fake.chunks().len(), stored, "nothing was sent");
    // `last_ok` has a resolution of one second.
    thread::sleep(Duration::from_millis(1100));
    r.t.set(r.t.get() + 60 * S);
    while r.tick(&b) == Step::Again {}
    assert_eq!(r.j(), first);
}

/// Section 1: a panic anywhere in an uploader thread never ends the process or the thread and is
/// not raised again: the guard writes one `goalcup.log` line per panic, the upload thread's
/// `upload.json` says `waiting` with class `internal` (a beat's panic leaves it alone), and the
/// body starts again on its backoff, building its sender or beat anew, until `finish` lets go.
/// Partial cover: no scripted answer can panic the parser, so the case drives the guard itself.
#[test]
fn a_panic_in_a_round_or_a_beat_leaves_the_uploader_running() {
    let dir = tempfile::tempdir().unwrap();
    let j = Mutex::new(UploadJson::new(RUN_ID.into(), ENTRY.into()));
    let p = Policy {
        backoff_base: Duration::from_millis(1),
        ..Policy::default()
    };
    let (wake, rx) = std::sync::mpsc::channel::<()>();
    let runs = Cell::new(0);
    let body = || {
        runs.set(runs.get() + 1);
        assert!(runs.get() > 2, "a test panic");
    };
    guard(true, dir.path(), &j, &p, &rx, body);
    assert_eq!(runs.get(), 3, "started again after each panic");
    let e = j.lock().unwrap().clone();
    assert_eq!(e.state, State::Waiting);
    assert_eq!(e.last_error.map(|e| e.class), Some(Class::Internal));
    let log = || fs::read_to_string(dir.path().join("goalcup.log")).unwrap();
    assert_eq!(log().lines().count(), 2);
    // A beat's panic leaves `upload.json` alone; a guard whose wake is let go ends.
    let fresh = Mutex::new(UploadJson::new(RUN_ID.into(), ENTRY.into()));
    drop(wake);
    let (slow, boom) = (Policy::default(), || panic!("a test panic"));
    guard(false, dir.path(), &fresh, &slow, &rx, boom);
    assert_eq!(fresh.lock().unwrap().last_error, None);
    assert_eq!(log().lines().count(), 3);
}

/// R13-1: an uploader that has not had a position yet still writes what waits, from the last
/// confirmed offset (none here), so the end screen never says the server holds everything.
#[test]
fn what_waits_is_measured_before_the_server_answers() {
    let (mut r, _w, d) = rig(u64::MAX, 6);
    r.fake.inject(
        Route::Position,
        answer(503, json!({"error": "maintenance"})),
    );
    let b = Bound::Durable(d);
    while r.tick(&b) == Step::Again {}
    let j = r.j();
    assert_eq!(
        (j.durable_raw, j.waiting_bytes),
        chunk::waiting(&r.rec, 0, &b).unwrap()
    );
    assert!(j.waiting_bytes > 0, "{j:?}");
    assert!(r.fake.chunks().is_empty());
}

const BREAK: usize = 1 << 10;

/// A record of many index lines and a Sender whose cut never shrinks below 256 bytes.
fn small_min() -> (Rig, Bound) {
    let (mut r, w, _) = rig(u64::MAX, 240);
    let b = Bound::Durable(w.seal(at(241)).unwrap());
    let p = Policy {
        spread_first: false,
        min_chunk: 256,
        ..Policy::default()
    };
    r.s = Sender::new(&p, r.client.clone(), RUN_ID, ENTRY, r._dir.path());
    assert!(
        r.cat().len() > 8 * BREAK,
        "the test needs many small chunks"
    );
    (r, b)
}

/// A link that breaks every PUT longer than `BREAK` bytes still moves the whole record, in chunks
/// that fit through it.
#[test]
fn a_put_that_breaks_in_transit_is_followed_by_a_smaller_chunk() {
    let (mut r, b) = small_min();
    r.fake.break_puts_above(Some(BREAK));
    r.finish(&b);
    r.stored_once(&r.cat());
    assert!(r.fake.chunks().len() > 1);
}

/// Breaks every PUT longer than `BREAK` bytes until one chunk is stored, then lets every PUT
/// through, the clock moving `pace` at each read. The stored chunks' sizes.
fn sizes_after_a_shrink(pace: u64) -> Vec<usize> {
    let (mut r, b) = small_min();
    r.pace = pace;
    r.fake.break_puts_above(Some(BREAK));
    for _ in 0..50 {
        while r.tick(&b) == Step::Again {}
        if !r.fake.chunks().is_empty() {
            break;
        }
        r.t.set(r.s.backoff.next_try.map_or(r.t.get() + S, |m| m.0));
    }
    assert!(!r.fake.chunks().is_empty(), "nothing went through the link");
    r.fake.break_puts_above(None);
    r.finish(&b);
    r.stored_once(&r.cat());
    r.fake.chunks().iter().map(|c| c.body.len()).collect()
}

/// Once chunks go through quickly again, the cut grows back.
#[test]
fn a_quick_stored_chunk_grows_the_cut_again() {
    let sizes = sizes_after_a_shrink(0);
    assert!(sizes[1..].iter().any(|&n| n > BREAK), "{sizes:?}");
}

/// A stored chunk whose PUT took a minute or more leaves the cut as it was.
#[test]
fn a_slow_stored_chunk_keeps_the_cut() {
    let sizes = sizes_after_a_shrink(2 * 60 * S);
    assert!(sizes.iter().all(|&n| n <= BREAK), "{sizes:?}");
}

/// A PUT the server refused with a status leaves the cut as it was: the retry sends the same chunk.
#[test]
fn a_put_refused_with_a_status_does_not_shrink_the_cut() {
    let (mut r, b) = small_min();
    r.fake
        .inject(Route::Chunk, answer(503, json!({"error": "unavailable"})));
    r.finish(&b);
    r.stored_once(&r.cat());
    assert_eq!(r.fake.chunks().len(), 1, "the whole record in one chunk");
}

/// After a shrink, the live entry's small chunks stored quickly leave the cut where it is: a later
/// backlog goes up in chunks of the shrunk size, not in one PUT of up to 32 MiB.
#[test]
fn small_quick_chunks_do_not_grow_a_shrunk_cut() {
    let (mut r, all) = small_min();
    let lines = r.lines(0);
    let upto = |i: usize| {
        Bound::Durable(Durable {
            part: part_name(0),
            index_len: 0,
            line: lines[i],
        })
    };
    r.fake.break_puts_above(Some(BREAK));
    for _ in 0..50 {
        while r.tick(&all) == Step::Again {}
        if !r.fake.chunks().is_empty() {
            break;
        }
        r.t.set(r.s.backoff.next_try.map_or(r.t.get() + S, |m| m.0));
    }
    r.fake.break_puts_above(None);
    let done = r.j().confirmed.expect("one chunk went through").seq;
    let from = lines.iter().position(|l| l.seq == done).unwrap() + 1;
    // The live entry: one link a round, each stored at once.
    let round = Policy::default().round.as_nanos() as u64;
    for i in from..from + 20 {
        r.t.set(r.t.get() + round);
        r.finish(&upto(i));
    }
    let before = r.fake.chunks().len();
    assert_eq!(before, 21, "one chunk per link");
    r.t.set(r.t.get() + round);
    r.finish(&all);
    r.stored_once(&r.cat());
    let sizes: Vec<usize> = r.fake.chunks()[before..]
        .iter()
        .map(|c| c.body.len())
        .collect();
    assert!(sizes[0] <= 2 * BREAK, "{sizes:?}");
}
