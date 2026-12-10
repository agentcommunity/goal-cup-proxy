//! The server copy check (PRD-08 section 3, seam S13): exit codes and results only.

mod common;

use common::*;
use goalcup_format::read::{part_files, read_index};
use goalcup_format::{EndReason, hex};
use goalcup_verify::server::IDS;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// Entry `d` as fetch-run lays it out (the keys the verifier reads): one chunk per index line,
/// the entry row and the last heartbeat from the seal's totals; `f` then changes the copy or its
/// fetch.json, and a null fetch.json is not written.
fn fetch(d: &Path, name: &str, f: impl FnOnce(&Path, &mut Value)) -> PathBuf {
    let out = fetched(d, &tmp(name)).join(ENTRY);
    let (mut chunks, mut raw, mut prev) = (vec![], 0, "0".repeat(64));
    for p in part_files(&d.join("rec")).unwrap() {
        let (b, mut c0) = (fs::read(&p).unwrap(), 0);
        for l in read_index(&p.with_extension("").with_extension("idx")).unwrap() {
            let b = &b[c0..l.c_end as usize];
            chunks.push(
                json!({"offset": raw, "length": l.raw_end - raw, "bytes": b.len(),
                "sha256": hex(&Sha256::digest(b)), "first_seq": chunks.len(), "last_seq": l.seq,
                "prev": prev, "head": hex(&l.hash)}),
            );
            (raw, prev, c0) = (l.raw_end, hex(&l.hash), l.c_end as usize);
        }
    }
    let mut seal = Value::Null;
    edit_event(&mut read_records(&d.join("rec")), "seal", 0, |v| {
        seal = v.clone()
    });
    let t = &seal["totals"];
    let n = t["http_post"].as_u64().unwrap_or(0) + t["ws_up_msgs"].as_u64().unwrap_or(0);
    let hb = json!({"recording": "ok", "model_requests": n, "counts": t});
    let mut doc = json!({"upload_offset": raw, "model_requests": n, "last_heartbeat": hb,
        "final": {"seq": chunks.len() - 1, "head": prev}, "chunks": chunks});
    f(&out, &mut doc);
    if !doc.is_null() {
        fs::write(out.join("fetch.json"), doc.to_string()).unwrap();
    }
    out
}

/// A sealed entry with four links, fetched, changed by `f` and checked with `--local`.
fn server(name: &str, f: impl FnOnce(&Path, &mut Value)) -> (i32, Value) {
    let mut e = Entry::new(name);
    e.standard();
    e.count();
    e.count();
    let d = e.seal();
    let local = ["--server", "--local", d.to_str().unwrap()];
    check(&fetch(&d, name, f), &local)
}

/// Rewrites the fetched rec.gcr.zst.
fn bytes(out: &Path, f: impl FnOnce(&mut Vec<u8>)) {
    let mut b = fs::read(out.join("rec.gcr.zst")).unwrap();
    f(&mut b);
    fs::write(out.join("rec.gcr.zst"), b).unwrap();
}

#[test]
fn copy_equal_to_local_part_files_passes() {
    let (code, v) = server("equal", |_, _| {});
    assert_eq!(code, 0, "{:?}", ids_with(&v, "fail"));
    for id in IDS {
        assert_eq!(result(&v, id), "pass", "{id}");
    }
    for k in ["whole", "equals_local", "db_match"] {
        assert_eq!(v["server"][k], true, "{k}");
    }
}

#[test]
fn fw9_one_flipped_byte_fails_the_copy() {
    let (code, v) = server("flip", |out, _| bytes(out, |b| b[100] ^= 1));
    assert_eq!(code, 2);
    assert_eq!(result(&v, "server_chunks_whole"), "fail");
    assert_eq!(result(&v, "server_equals_local"), "fail");
}

#[test]
fn missing_middle_chunk_fails() {
    let (code, v) = server("hole", |out, doc| {
        let gone = doc["chunks"].as_array_mut().unwrap().remove(1);
        let at = doc["chunks"][0]["bytes"].as_u64().unwrap() as usize;
        let n = gone["bytes"].as_u64().unwrap() as usize;
        bytes(out, |b| drop(b.drain(at..at + n)));
    });
    assert_eq!((code, result(&v, "server_chunks_whole")), (2, "fail"));
}

#[test]
fn copy_without_fetch_json_fails() {
    let (code, v) = server("bare", |_, doc| *doc = Value::Null);
    assert_eq!(code, 2);
    for id in IDS {
        assert_eq!(result(&v, id), "fail", "{id}");
    }
}

/// fetch-run stopped the copy at a bad object: a break, not an open end, also with no final.
#[test]
fn copy_stopped_by_fetch_run_fails() {
    let mut at = Value::Null;
    let (code, v) = server("cut", |out, doc| {
        let last = doc["chunks"].as_array_mut().unwrap().pop().unwrap();
        let n = last["bytes"].as_u64().unwrap() as usize;
        bytes(out, |b| b.truncate(b.len() - n));
        at = last["offset"].clone();
        doc["final"] = Value::Null;
        doc["missing"] = json!({"why": "object_bad", "offset": at});
    });
    assert_eq!((code, result(&v, "server_chunks_whole")), (2, "fail"));
    assert_eq!(item(&v, "server_chunks_whole")["first"]["o"], at);
}

/// L-VR2: a seal with no `reason` or no `totals` gets a report (`check` panics on no JSON).
#[test]
fn vr2_seal_without_reason_or_totals_is_reported() {
    for k in ["reason", "totals"] {
        let mut e = Entry::new(&format!("vr2-{k}"));
        e.standard();
        let d = mutate(&e.seal(), None, |r| {
            edit_event(r, "seal", 0, |v| {
                v.as_object_mut().unwrap().remove(k);
            })
        });
        let (code, v) = check(&fetch(&d, &format!("vr2-{k}-f"), |_, _| {}), &["--server"]);
        assert!(code < 3, "{k}");
        if k == "totals" {
            assert_eq!((code, result(&v, "counts_match_seal")), (2, "fail"));
        }
    }
}

#[test]
fn wrong_row_counts_fail_counts_match() {
    for at in ["/model_requests", "/last_heartbeat/counts/off_ms"] {
        let (code, v) = server("row", |_, doc| *doc.pointer_mut(at).unwrap() = 7.into());
        let r = result(&v, "server_counts_match");
        assert_eq!((code, r), (2, "fail"), "{at}");
    }
}

#[test]
fn open_end_is_named_and_counts_skip() {
    let (code, v) = server("open", |_, doc| doc["final"] = Value::Null);
    assert_eq!(code, 1, "{:?}", ids_with(&v, "fail"));
    assert_eq!(result(&v, "server_chunks_whole"), "named");
    assert_eq!(result(&v, "server_counts_match"), "skip");
}

/// L-FW3: a pruned entry is named on its own, and the server copy stands in for it: whole, with
/// `server_equals_local` skipped, when the first or every local part file is pruned.
#[test]
fn fw3_pruned_entry_is_named_and_server_copy_stands_in() {
    let mut e = Entry::new("pruned");
    e.standard();
    e.sleep(3_600_000);
    let now = e.clock.now();
    e.w.as_mut().unwrap().rotate_if_due(now).unwrap().unwrap();
    e.exchange(EndReason::Complete);
    e.count();
    let d = e.seal();
    let out = fetch(&d, "pruned", |_, _| {});
    let parts = part_files(&d.join("rec")).unwrap();
    let local = ["--server", "--local", d.to_str().unwrap()];
    for (n, gone) in [&parts[..1], &parts[1..]].into_iter().enumerate() {
        gone.iter().for_each(|p| fs::remove_file(p).unwrap());
        if n == 0 {
            let (code, v) = check(&d, &[]);
            assert_eq!((code, ids_with(&v, "fail").len()), (1, 0));
            assert_eq!(ids_with(&v, "named"), ["parts_pruned"]);
        }
        let (code, v) = check(&out, &local);
        let r = ["server_chunks_whole", "server_equals_local"].map(|id| result(&v, id));
        assert_eq!((code, r), (0, ["pass", "skip"]), "{n}");
    }
    // A folder that never was an entry is no pruned entry: unreadable input, exit 3.
    let (o, wrong) = (out.to_str().unwrap(), tmp("pruned-wrong"));
    let args = ["check", o, "--server", "--local", wrong.to_str().unwrap()];
    assert_eq!(run(&args).0, 3);
}

/// A fetched run of two entries, the second an empty copy with `doc` as its fetch.json: the exit
/// code and the second entry's report.
fn with_empty_entry(name: &str, doc: Value) -> (i32, Value) {
    let mut e = Entry::new(name);
    e.standard();
    e.count();
    let d = e.seal();
    let run = fetch(&d, name, |_, _| {}).parent().unwrap().to_path_buf();
    let empty = run.join("e1111111111111111");
    fs::create_dir_all(&empty).unwrap();
    fs::write(empty.join("rec.gcr.zst"), b"").unwrap();
    fs::write(empty.join("fetch.json"), doc.to_string()).unwrap();
    let (code, mut v) = check(&run, &["--server"]);
    (code, v["entries"][1].take())
}

/// The result and why of check `id` in one entry's report.
fn entry_check(en: &Value, id: &str) -> (String, String) {
    let c = en["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id);
    let c = c.unwrap();
    (
        c["result"].as_str().unwrap().into(),
        c["why"].as_str().unwrap().into(),
    )
}

/// FV-3: an entry the server opened but that never took a byte is named, and does not fail the run.
#[test]
fn an_entry_with_no_uploaded_byte_is_named_not_failed() {
    let doc = json!({"chunks": [], "final": null, "last_heartbeat": null, "heartbeats": [],
        "upload_offset": 0, "model_requests": 0});
    let (code, en) = with_empty_entry("none", doc);
    assert_eq!(entry_check(&en, "inv1").0, "named");
    assert!(
        en["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["result"] != "fail"),
        "{en}"
    );
    assert_ne!(code, 2);
}

/// An entry whose server row and heartbeat saw 905 model requests, with no chunk on the server,
/// is a lost recording: it fails, and the why names what the server saw.
#[test]
fn an_empty_copy_of_an_entry_the_server_saw_work_in_fails() {
    let hb = json!({"recording": "ok", "model_requests": 905});
    let doc = json!({"chunks": [], "final": null, "last_heartbeat": hb, "heartbeats": [hb],
        "upload_offset": 0, "model_requests": 905});
    let (code, en) = with_empty_entry("saw-work", doc);
    let (res, why) = entry_check(&en, "inv1");
    assert_eq!(res, "fail", "{en}");
    assert!(why.contains("905"), "{why}");
    assert_eq!(code, 2);
}

/// A copy that fetch-run cut before its first object is not an entry the server holds nothing of.
#[test]
fn an_empty_copy_cut_by_fetch_run_is_not_called_empty() {
    let missing = json!({"from_offset": 0, "from_seq": 0, "to_seq": null, "why": "object_bad",
        "offset": 0, "r2_key": "traces/x"});
    let doc = json!({"chunks": [], "final": null, "last_heartbeat": null, "heartbeats": [],
        "upload_offset": 0, "model_requests": 0, "missing": missing});
    let (code, en) = with_empty_entry("cut-first", doc);
    assert!(!en.to_string().contains("holds no byte"), "{en}");
    assert_eq!(entry_check(&en, "inv1").0, "fail", "{en}");
    assert_eq!(code, 2);
}
