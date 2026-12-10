//! `goalcup-verify check` on PRD-01's 14 invariants (PRD-08 section 3, "Integrity"): a clean
//! entry passes, as part files and as a fetched copy; one mutation per invariant, plus wrong or
//! missing COUNT and seal keys, a broken PART chain, a torn tail and a repeated native `path`
//! and `gen`, fails its own check with exit 2 (PRD-17 VR3: never 3); an unknown record kind and
//! GAP reason 8 only warn.

mod common;

use common::*;
use goalcup_format::codec::Record;
use goalcup_format::read::part_files;
use goalcup_format::{GapReason, StreamKind};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn is_open(r: &Record, kind: StreamKind) -> bool {
    matches!(r, Record::Open { skind, .. } if *skind == kind)
}

/// A sid of the first OPEN of this kind.
fn sid_of(recs: &[Record], kind: StreamKind) -> u64 {
    match &recs[find(recs, |r| is_open(r, kind))] {
        Record::Open { sid, .. } => *sid,
        _ => unreachable!(),
    }
}

fn bump(v: &mut Value, k: &str, by: u64) {
    v[k] = json!(v[k].as_u64().unwrap() + by);
}

/// An entry with the clean content written, not yet sealed.
fn standard(name: &str) -> Entry {
    let mut e = Entry::new(name);
    e.standard();
    e
}

fn m_no_part_first(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        r.remove(0);
    })
}

fn m_link_seq_hole(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        for rec in r.iter_mut() {
            if let Record::Link { seq, .. } = rec
                && *seq > 0
            {
                *seq += 1;
            }
        }
    })
}

fn m_link_wrong_hash(name: &str) -> PathBuf {
    mutate(&clean(name), Some(0), |_| {})
}

fn m_data_before_open(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let i = find(r, |x| is_open(x, StreamKind::HttpReq));
        r.swap(i, i + 1);
    })
}

fn m_offset_hole(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let s = sid_of(r, StreamKind::Native);
        let i = find(
            r,
            |x| matches!(x, Record::Data { sid, off, .. } if *sid == s && *off > 0),
        );
        if let Record::Data { off, .. } = &mut r[i] {
            *off += 10;
        }
        let j = find(r, |x| matches!(x, Record::End { sid, .. } if *sid == s));
        if let Record::End { seen, .. } = &mut r[j] {
            *seen += 10;
        }
    })
}

fn m_mask_over_text(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let i = find(r, |x| matches!(x, Record::Mask { .. }));
        if let Record::Mask { off, .. } = &mut r[i] {
            *off = 0;
        }
    })
}

/// L-VR2: a MASK at the top of u64 overflows no sum (a panic would be exit 3).
fn m_mask_at_top(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let i = find(r, |x| matches!(x, Record::Mask { .. }));
        if let Record::Mask { off, len, .. } = &mut r[i] {
            (*off, *len) = (u64::MAX - 1, 2);
        }
    })
}

fn m_boot_without_gap(name: &str) -> PathBuf {
    let mut e = standard(name);
    e.crash("killed", 5_000);
    e.count();
    mutate(&e.seal(), None, |r| {
        let down = GapReason::RecorderDown;
        r.retain(|x| !matches!(x, Record::Gap { reason, .. } if *reason == down));
    })
}

fn m_count_off_by_one(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        edit_event(r, "count", 0, |v| bump(v, "http_post", 1))
    })
}

fn m_count_key_missing(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        edit_event(r, "count", 0, |v| {
            v.as_object_mut().unwrap().remove("http_post");
        })
    })
}

fn m_record_after_seal(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let json = br#"{"ev":"note","what":"outlived","count":1,"programs":["fake"]}"#.to_vec();
        r.push(Record::Event {
            t: MONO0 + 3_600_000 * MS,
            json,
        });
    })
}

fn m_resp_names_missing_req(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let i = find(r, |x| is_open(x, StreamKind::HttpResp));
        if let Record::Open { req, .. } = &mut r[i] {
            *req = 99;
        }
    })
}

fn m_stream_without_end(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let s = sid_of(r, StreamKind::WsDown);
        r.retain(|x| !matches!(x, Record::End { sid, .. } if *sid == s));
    })
}

fn m_seen_off(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let s = sid_of(r, StreamKind::HttpReq);
        let i = find(r, |x| matches!(x, Record::End { sid, .. } if *sid == s));
        if let Record::End { seen, .. } = &mut r[i] {
            *seen += 5;
        }
    })
}

fn m_gap_without_extent(name: &str) -> PathBuf {
    let mut e = standard(name);
    let tail = json!({"guard": "held_bytes", "limit": 1});
    e.gap(0, GapReason::MemoryGuard, 0, 0, 0, tail);
    e.seal()
}

fn m_count_silence(name: &str) -> PathBuf {
    let mut e = standard(name);
    e.idle(200_000);
    e.count();
    e.seal()
}

/// A COUNT more than 180 s late, written by recovery at the dead boot's last kept LINK.
fn m_count_silence_then_crash(name: &str) -> PathBuf {
    let mut e = standard(name);
    e.idle(200_000);
    e.crash("killed", 1_000);
    e.seal()
}

fn m_native_resume_hole(name: &str) -> PathBuf {
    let mut e = standard(name);
    e.crash("killed", 1_000);
    e.native("fake:sessions/s1.jsonl", 0, 50);
    e.seal()
}

fn m_seal_totals_wrong(name: &str) -> PathBuf {
    standard(name).seal_with(|t| bump(t, "http_post", 1))
}

fn m_seal_totals_key_missing(name: &str) -> PathBuf {
    standard(name).seal_with(|t| {
        t.as_object_mut().unwrap().remove("hosts");
    })
}

fn m_torn_tail(name: &str) -> PathBuf {
    let d = clean(name);
    // An EVENT that says 32 body bytes and holds 1.
    append_raw(&d, &[0x07, 0x20, 0x00]);
    d
}

/// The same cut record in an entry that is not sealed: the recorder closes a frame only at a
/// LINK, so a closed frame never ends inside a record, sealed or not.
fn m_torn_tail_unsealed(name: &str) -> PathBuf {
    let d = mutate(&clean(name), None, |r| {
        let ev = |j: &[u8]| serde_json::from_slice::<Value>(j).unwrap()["ev"].clone();
        r.truncate(find(
            r,
            |x| matches!(x, Record::Event { json, .. } if ev(json) == "seal"),
        ));
    });
    append_raw(&d, &[0x07, 0x20, 0x00]);
    d
}

fn m_native_path_gen_twice(name: &str) -> PathBuf {
    let mut e = standard(name);
    e.native("fake:sessions/s1.jsonl", 0, 22);
    e.seal()
}

fn m_gap_reason_8(name: &str) -> PathBuf {
    let mut e = standard(name);
    e.gap(0, GapReason::from_u8(8), 1_000, 0, 1, Value::Null);
    e.seal()
}

fn m_event_not_json(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let i = find(r, |x| matches!(x, Record::Event { .. }));
        if let Record::Event { json, .. } = &mut r[i] {
            *json = b"{not json".to_vec();
        }
    })
}

fn m_end_tail_not_json(name: &str) -> PathBuf {
    mutate(&clean(name), None, |r| {
        let i = find(r, |x| matches!(x, Record::End { .. }));
        if let Record::End { tail, .. } = &mut r[i] {
            *tail = b"{not json".to_vec();
        }
    })
}

/// A sealed entry of two part files: the recorder died and a second boot came back.
fn two_parts(name: &str) -> PathBuf {
    let mut e = standard(name);
    e.crash("killed", 5_000);
    e.count();
    e.seal()
}

fn m_part_prev_wrong(name: &str) -> PathBuf {
    mutate_part(&two_parts(name), 1, |r| {
        if let Record::Part { prev, .. } = r {
            prev[0] ^= 1;
        }
    })
}

fn m_part_raw_offset_wrong(name: &str) -> PathBuf {
    mutate_part(&two_parts(name), 1, |r| {
        if let Record::Part { raw_offset, .. } = r {
            *raw_offset += 1;
        }
    })
}

fn m_part_number_skips(name: &str) -> PathBuf {
    mutate_part(&two_parts(name), 1, |r| {
        if let Record::Part { part, .. } = r {
            *part += 1;
        }
    })
}

fn m_part_entry_name_changes(name: &str) -> PathBuf {
    mutate_part(&two_parts(name), 1, |r| {
        if let Record::Part { entry, .. } = r {
            *entry = "efedcba9876543210".into();
        }
    })
}

/// After the seal's frame ends, a new frame begins and is never closed.
fn m_frame_sealed_then_open(name: &str) -> PathBuf {
    let d = clean(name);
    let last = part_files(&d.join("rec")).unwrap().pop().unwrap();
    let mut b = fs::read(&last).unwrap();
    let frame = zstd::encode_all(&b"\x07\x00"[..], 3).unwrap();
    // The frame's header and nothing of its block.
    b.extend_from_slice(&frame[..frame.len() - 5]);
    fs::write(last, b).unwrap();
    d
}

type Build = fn(&str) -> PathBuf;

/// PRD-17 VR3: every mutation fails its own check with exit 2, never 3. (check id, builder).
const FAILS: &[(&str, Build)] = &[
    ("inv1", m_no_part_first),
    ("inv2", m_link_seq_hole),
    ("inv2", m_link_wrong_hash),
    ("inv3", m_data_before_open),
    ("inv4", m_offset_hole),
    ("inv5", m_mask_over_text),
    ("inv5", m_mask_at_top),
    ("inv6", m_boot_without_gap),
    ("inv7", m_count_off_by_one),
    ("inv7", m_count_key_missing),
    ("inv8", m_record_after_seal),
    ("inv9", m_resp_names_missing_req),
    ("streams_closed", m_stream_without_end),
    ("seen_matches_written", m_seen_off),
    ("gap_has_end", m_gap_without_extent),
    ("recorder_alive", m_count_silence),
    ("recorder_alive", m_count_silence_then_crash),
    ("inv14", m_native_resume_hole),
    ("counts_match_seal", m_seal_totals_wrong),
    ("counts_match_seal", m_seal_totals_key_missing),
    ("torn_tail", m_torn_tail),
    ("torn_tail", m_torn_tail_unsealed),
    ("native_path_gen", m_native_path_gen_twice),
    ("record_json", m_event_not_json),
    ("record_json", m_end_tail_not_json),
    ("inv2", m_part_prev_wrong),
    ("inv1", m_part_raw_offset_wrong),
    ("inv1", m_part_number_skips),
    ("inv1", m_part_entry_name_changes),
    ("inv8", m_frame_sealed_then_open),
];

/// The two-part entry the PART mutations start from, rewritten with no change, passes.
#[test]
fn a_two_part_entry_passes() {
    let (code, v) = check(&mutate_part(&two_parts("two-parts"), 1, |_| {}), &[]);
    assert_eq!(result(&v, "inv1"), "pass");
    assert_eq!(result(&v, "inv2"), "pass");
    assert_ne!(code, 2, "{:?}", ids_with(&v, "fail"));
}

/// What the recorder writes for no tail (empty bytes) or a `Value::Null` one (`null`) is JSON.
#[test]
fn a_null_tail_is_fine() {
    let d = mutate(&clean("null-tail"), None, |r| {
        let i = find(
            r,
            |x| matches!(x, Record::End { tail, .. } if tail.is_empty()),
        );
        if let Record::End { tail, .. } = &mut r[i] {
            *tail = b"null".to_vec();
        }
        assert!(
            r.iter()
                .any(|x| matches!(x, Record::End { tail, .. } if tail.is_empty()))
        );
    });
    let (code, v) = check(&d, &[]);
    assert_eq!(result(&v, "record_json"), "pass");
    assert_eq!(code, 0, "{:?}", ids_with(&v, "fail"));
}

#[test]
fn vr3_every_mutation_fails_its_check_with_exit_2() {
    for (i, (id, build)) in FAILS.iter().enumerate() {
        let (code, v) = check(&build(&format!("vr3-{i}")), &[]);
        assert_eq!(result(&v, id), "fail", "mutation {i} ({id})");
        assert_eq!(code, 2, "mutation {i} ({id})");
    }
}

#[test]
fn a_torn_tail_counts_the_cut_record_in_bytes_raw() {
    let (_, whole) = check(&clean("torn-raw-a"), &[]);
    let (code, v) = check(&m_torn_tail("torn-raw-b"), &[]);
    assert_eq!(code, 2);
    assert_eq!(result(&v, "torn_tail"), "fail");
    // The cut record's three bytes are taken, so they are counted.
    let raw = |v: &Value| v["entries"][0]["bytes"]["raw"].as_u64().unwrap();
    assert_eq!(raw(&v), raw(&whole) + 3);
}

#[test]
fn clean_entry_passes_as_parts_and_as_fetched_copy() {
    let d = clean("clean");
    let (code, v) = check(&d, &[]);
    assert_eq!(code, 0, "{:?}", ids_with(&v, "fail"));
    assert_eq!(v["result"], "pass");
    for n in 1..=9 {
        assert_eq!(result(&v, &format!("inv{n}")), "pass", "inv{n}");
    }
    for id in [
        "streams_closed",
        "seen_matches_written",
        "gap_has_end",
        "recorder_alive",
        "inv14",
        "counts_match_seal",
        "torn_tail",
        "native_path_gen",
        "gaps_named",
        "record_decode",
    ] {
        assert_eq!(result(&v, id), "pass", "{id}");
    }
    let e = &v["entries"][0];
    assert_eq!(e["sealed"], true);
    assert_eq!(e["boots"], 1);
    assert_eq!(e["label"], "wire_and_native");
    // One POST and one WebSocket client message: the participant's "model requests written".
    assert_eq!(e["counts"]["model_requests"], 2);

    let out = fetched(&d, &tmp("clean-fetched"));
    let (code, v) = check(&out, &[]);
    assert_eq!(code, 0, "{:?}", ids_with(&v, "fail"));
}

#[test]
fn counts_apart_by_a_suspend_pass() {
    let mut e = standard("suspend");
    e.sleep(200_000);
    e.count();
    let (code, v) = check(&e.seal(), &[]);
    assert_eq!(result(&v, "recorder_alive"), "pass");
    assert_eq!(code, 0, "{:?}", ids_with(&v, "fail"));
}

#[test]
fn a_suspend_written_after_its_late_count_passes() {
    // The recorder's order after a wake: COUNT, suspend, LINK.
    let mut e = standard("suspend-after-count");
    e.wake(1_800_000, 1_800_000);
    e.count();
    let (code, v) = check(&e.seal(), &[]);
    assert_eq!(result(&v, "recorder_alive"), "pass");
    assert_eq!(code, 0, "{:?}", ids_with(&v, "fail"));
}

#[test]
fn a_late_count_its_suspend_does_not_cover_fails() {
    let mut e = standard("suspend-too-short");
    e.wake(1_800_000, 60_000);
    e.count();
    let (_, v) = check(&e.seal(), &[]);
    assert_eq!(result(&v, "recorder_alive"), "fail");
}

#[test]
fn unknown_record_kind_warns_and_keeps_the_exit() {
    let mut e = standard("unknown-kind");
    e.put(Record::Unknown {
        kind: 0x20,
        body: b"future".to_vec(),
    });
    e.count();
    let (code, v) = check(&e.seal(), &[]);
    assert_eq!(result(&v, "record_kind_unknown"), "warn");
    assert_eq!(code, 0, "{:?}", ids_with(&v, "fail"));
}

#[test]
fn gap_reason_8_warns_and_does_not_crash() {
    let (code, v) = check(&m_gap_reason_8("gap-reason-8"), &[]);
    assert_eq!(result(&v, "gap_reason_unknown"), "warn");
    // A GAP is a named loss: exit 1, from `gaps_named`, never a crash.
    assert_eq!(result(&v, "gaps_named"), "named");
    assert_eq!(code, 1, "{:?}", ids_with(&v, "fail"));
}

/// A warn moves no exit, but the text form still prints it.
#[test]
fn a_warn_is_printed_in_the_text_form() {
    let t = text(&m_gap_reason_8("gap-reason-8-text"));
    assert!(t.contains("gap_reason_unknown warn"), "{t}");
}

/// The verifier's own sentences print as written: an apostrophe is not escaped.
#[test]
fn the_text_form_prints_an_apostrophe_as_is() {
    let t = text(&m_seal_totals_wrong("apostrophe-text"));
    assert!(t.contains("the seal's totals differ"), "{t}");
}

#[test]
fn missing_input_exits_3() {
    let gone = tmp("missing").join("no-such-entry");
    let (code, _) = run(&["check", gone.to_str().unwrap(), "--json"]);
    assert_eq!(code, 3);
}
