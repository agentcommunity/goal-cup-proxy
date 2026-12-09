//! The secret scan (PRD-08 section 3, seam S12): exit codes, hit lists and MASK counts only.

mod common;

use base64::{Engine, engine::general_purpose::STANDARD};
use common::*;
use goalcup_format::StreamKind::{HttpReq, HttpResp, Native};
use goalcup_format::{EndReason, GapReason, Record};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A planted value of no secret shape; `/` and `+` give it a percent form.
fn known() -> String {
    format!("zq{}/{}+{}", "Vx".repeat(6), "Wy".repeat(6), "Uz".repeat(6))
}

/// An entry with one stream (sid 1, an SSE response or a request) of `pieces`, then MASKs of
/// (off, len, rule); rule 0 is `bearer`, 2 `fail_closed`.
fn entry(name: &str, sse: bool, pieces: &[Vec<u8>], masks: &[[u64; 3]]) -> PathBuf {
    let mut e = Entry::new(name);
    let meta = json!({"status": 200, "headers": [["content-type", "text/event-stream"]]});
    let (sid, mut at) = (e.open([HttpReq, HttpResp][usize::from(sse)], 0, 0, meta), 0);
    for p in pieces {
        e.data(sid, at, 0, p);
        at += p.len() as u64;
    }
    for &[off, len, rule] in masks {
        e.put(Record::Mask {
            sid,
            off,
            len,
            rule,
        });
    }
    e.end(sid, EndReason::Complete, at, Value::Null);
    e.seal()
}

/// `secrets <paths> --known <file>` fed `stdin`, never with `--json`: stdout is still the report.
fn scan(paths: &[&Path], stdin: &[u8]) -> (i32, Value) {
    let k = tmp("known").join("known");
    std::fs::write(&k, known() + "\r\n\n").unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_goalcup-verify"));
    let c = c.arg("secrets").args(paths).arg("--known").arg(&k);
    let (i, o) = (Stdio::piped(), Stdio::piped());
    let mut c = c.stdin(i).stdout(o).spawn().unwrap();
    let _ = std::io::Write::write_all(&mut c.stdin.take().unwrap(), stdin);
    let out = c.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).expect("the report on stdout");
    assert!(v["masks"].is_object() && v["known_values"] == 1, "{v}");
    (out.status.code().unwrap_or(-1), v)
}

/// The exit, the lengths of `known_hits`, `shape_hits`, `glued_shape` and `big_masks`, the report.
fn lens(name: &str, pieces: &[Vec<u8>], masks: &[[u64; 3]]) -> (i32, [Option<usize>; 4], Value) {
    let (code, v) = scan(&[&entry(name, false, pieces, masks)], b"");
    let lists = ["known_hits", "shape_hits", "glued_shape", "big_masks"];
    (code, lists.map(|l| v[l].as_array().map(Vec::len)), v)
}

/// One known hit of `form`, counted once, in the stream (or its joined deltas).
fn found(name: &str, sse: bool, pieces: &[Vec<u8>], form: &str) {
    let (code, v) = scan(&[&entry(name, sse, pieces, &[])], b"");
    let h = &v["known_hits"];
    let got = (code, h.as_array().map(Vec::len), &h[0]["form"], &h[0]["n"]);
    assert_eq!(got, (2, Some(1), &json!(form), &json!(1)), "{name}: {v}");
    let end = [".1", ".1/deltas"][usize::from(sse)];
    let at = h[0]["in"].as_str().unwrap_or("");
    assert!(at.ends_with(end), "{name}: {v}");
}

#[test]
fn secrets_known_value_found_split_base64_percent_and_in_sse_deltas() {
    let k = known();
    let b64 = |pad: usize| STANDARD.encode([&b"ab"[..pad], k.as_bytes(), b"!"].concat());
    let d = |p: &str| format!("data: {}\n\n", json!({"type": "x.delta", "delta": p}));
    let cc = |p: &str| {
        format!(
            "data: {}\n\n",
            json!({"choices": [{"delta": {"content": p}}]})
        )
    };
    let (one, two) = k.as_bytes().split_at(9);
    found("split", false, &[one.to_vec(), two.to_vec()], "raw");
    for (pad, form) in ["base64_0", "base64_1", "base64_2"].into_iter().enumerate() {
        found(form, false, &[b64(pad).into_bytes()], form);
    }
    let pct = k.replace('/', "%2F").replace('+', "%2B");
    found("percent", false, &[pct.into_bytes()], "percent");
    let (a, b, c) = (&k[..8], &k[8..20], &k[20..]);
    found("sse", true, &[d(a).into(), d(b).into(), d(c).into()], "raw");
    found(
        "chat",
        true,
        &[cc(a).into(), cc(b).into(), cc(c).into()],
        "raw",
    );
}

#[test]
fn secrets_masked_glued_spaced_and_big_spans() {
    let (n, shape) = (known().len() as u64, format!("sk-{}", "Ab1".repeat(8)));
    let stars = |n: u64| "*".repeat(n as usize).into_bytes();
    let (code, got, v) = lens("starred", &[b"k=".to_vec(), stars(n)], &[[2, n, 0]]);
    assert_eq!(
        (code, got, &v["masks"]),
        (0, [Some(0); 4], &json!({"bearer": 1}))
    );
    let (code, got, v) = lens("glued", &[format!("x{shape}").into()], &[]);
    assert_eq!(
        (code, got, &v["result"]),
        (0, [0, 0, 1, 0].map(Some), &json!("warn"))
    );
    assert_eq!(v["glued_shape"][0]["kind"], "openai_key");
    for glue in ["very", "mailto:A"] {
        let (code, got, _) = lens("prose", &[format!("{glue}{shape}-end").into()], &[]);
        assert_eq!((code, got), (0, [0, 0, 1, 0].map(Some)), "{glue}");
    }
    // Where the masker's left guard still masks, the key is a shape hit, not glued.
    let before = [
        " ",
        "\\n",
        "%0A",
        "\u{1b}[0m",
        "\\u001B[1;31m",
        "\\x1B[0m",
        "\\u00e9",
    ];
    for b in before {
        let (code, got, _) = lens("spaced", &[format!("x{b}{shape}").into()], &[]);
        assert_eq!((code, got), (2, [0, 1, 0, 0].map(Some)), "{b:?}");
    }
    let halves = [[0, 10240, 2], [10240, 10240, 2]];
    let (code, got, v) = lens("closed", &[stars(10240), stars(10240)], &halves);
    assert_eq!((code, got), (0, [Some(0); 4]));
    assert_eq!(v["masks"], json!({"fail_closed": 1}));
    assert_eq!(v["mask_bytes"]["fail_closed"], 20480);
    let (code, got, v) = lens("big", &[stars(20480)], &[[0, 20480, 0]]);
    assert_eq!((code, got), (2, [0, 0, 0, 1].map(Some)));
    assert_eq!(v["masks"], json!({"bearer": 1}));
}

#[test]
fn secrets_known_value_found_in_a_raw_file_and_on_stdin() {
    let (log, k) = (tmp("raw").join("harness.log"), known());
    std::fs::write(&log, format!("one\ntwo {k} three\n")).unwrap();
    for (path, stdin) in [(log.as_path(), &b""[..]), (Path::new("-"), k.as_bytes())] {
        let (code, v) = scan(&[path], stdin);
        let hits = v["known_hits"].as_array().map(Vec::len);
        assert_eq!((code, hits), (2, Some(1)));
        assert_eq!(v["inputs"][0]["as"], "raw");
    }
    // A run folder: the entry's record, its loose files and the run's are all read, not the
    // recorder's own `rec/` (the run CA key); a symlink loop leaves the input partial.
    let e = entry("run", false, &[b"clean".to_vec()], &[]);
    let run = e.parent().unwrap();
    std::fs::write(e.join("rec/run-ca.key"), &k).unwrap();
    assert_eq!(scan(&[&e.join("rec")], b"").0, 0);
    std::fs::write(e.join("goalcup.log"), &k).unwrap();
    std::fs::write(run.join("notes.txt"), &k).unwrap();
    std::os::unix::fs::symlink(".", run.join("self")).unwrap();
    let (code, v) = scan(&[run], b"");
    let hits = v["known_hits"].as_array().map(Vec::len);
    assert_eq!(
        (code, hits, &v["inputs"][0]["as"]),
        (2, Some(2), &json!("record")),
        "{v}"
    );
    assert_eq!(v["inputs"][0]["read"], "partial");
    // Part files copied into a folder of another name: its other files are read too.
    let loose = tmp("loose");
    for d in std::fs::read_dir(e.join("rec")).unwrap() {
        let d = d.unwrap().path();
        let n = d.file_name().unwrap().to_string_lossy().into_owned();
        if n.starts_with("rec-") {
            std::fs::copy(&d, loose.join(n)).unwrap();
        }
    }
    std::fs::write(loose.join("harness.log"), &k).unwrap();
    let (code, v) = scan(&[&loose], b"");
    let hits = v["known_hits"].as_array().map(Vec::len);
    assert_eq!(
        (code, hits, &v["inputs"][0]["as"]),
        (2, Some(1), &json!("record")),
        "{v}"
    );
}

/// A clean entry plus one session file holding `body`.
fn with_file(name: &str, body: &[u8]) -> PathBuf {
    let mut e = Entry::new(name);
    e.standard();
    let meta = json!({"path": "fake:notes.txt", "gen": 0, "size_at_open": 0, "from": 0,
        "fid": "1a2c"});
    let s = e.open(Native, 0, 0, meta);
    e.data(s, 0, 0, body);
    e.end(s, EndReason::Complete, body.len() as u64, Value::Null);
    e.seal()
}

/// Runs `secrets` on an SSE response of `pieces` within 10 s (debug builds included); the report.
fn scan_within_10s(name: &str, pieces: &[Vec<u8>]) -> (i32, Value) {
    let e = entry(name, true, pieces, &[]);
    let t = std::time::Instant::now();
    let got = scan(&[&e], b"");
    let took = t.elapsed();
    eprintln!("{name}: {took:?}");
    assert!(took.as_secs() < 10, "{name}: {took:?}");
    got
}

#[test]
fn secrets_check_known_adds_the_secrets_check() {
    let (path, k) = (tmp("check-known").join("known"), known());
    std::fs::write(&path, &k).unwrap();
    let args = ["--known", path.to_str().unwrap()];
    let (code, v) = check(&with_file("check-dirty", k.as_bytes()), &args);
    assert_eq!((code, ids_with(&v, "fail")), (2, vec!["secrets".into()]));
    let (code, v) = check(&clean("check-clean"), &args);
    assert_eq!((code, result(&v, "secrets")), (0, "pass"));
}

#[test]
fn plain_check_reports_a_secrets_check_and_fails_on_a_shape() {
    // Key-shaped, built at run time: no real key.
    let key = format!("sk-ant-api03-{}", "A".repeat(90));
    let (code, v) = check(&with_file("plain-dirty", key.as_bytes()), &[]);
    assert_eq!((code, ids_with(&v, "fail")), (2, vec!["secrets".into()]));
    // The text form names it too.
    let out = Command::new(env!("CARGO_BIN_EXE_goalcup-verify"))
        .arg("check")
        .arg(with_file("plain-text", key.as_bytes()))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2));
    assert!(text.contains("secrets fail"), "{text}");
    assert!(!text.contains(&key), "{text}");
}

#[test]
fn plain_check_says_no_known_values_were_given() {
    let (code, v) = check(&clean("plain-clean"), &[]);
    assert_eq!((code, result(&v, "secrets")), (0, "pass"));
    let why = item(&v, "secrets")["why"].as_str().unwrap();
    assert!(why.contains("shapes only"), "{why}");
}

#[test]
fn one_big_sse_line_scans_in_linear_time() {
    // 32 MiB of one `data:` line with no newline, in 64 KiB DATA pieces, as the recorder writes.
    let mut pieces = vec![b"data: ".to_vec()];
    pieces.extend((0..512).map(|_| vec![b'x'; 64 << 10]));
    let (code, v) = scan_within_10s("big-line", &pieces);
    // The line is over 1 MiB: its bytes are scanned raw, its deltas not joined, and that is a
    // fact, not a loss.
    assert_eq!((code, &v["result"]), (0, &json!("pass")), "{v}");
    assert_eq!(v["lines_not_parsed"], 1, "{v}");
}

#[test]
fn a_million_tiny_lines_finish() {
    let all = b"data:x\n".repeat(1_000_000);
    let pieces: Vec<Vec<u8>> = all.chunks(64 << 10).map(<[u8]>::to_vec).collect();
    let (code, v) = scan_within_10s("tiny-lines", &pieces);
    assert_eq!((code, &v["result"]), (0, &json!("pass")), "{v}");
}

#[test]
fn a_data_off_near_u64_max_does_not_panic() {
    let mut e = Entry::new("data-max");
    e.standard();
    let s = e.open(HttpReq, 0, 0, json!({}));
    e.data(s, u64::MAX - 1, 0, b"clean");
    e.end(s, EndReason::Complete, 5, Value::Null);
    let (code, _) = run(&["check", e.seal().to_str().unwrap(), "--json"]);
    assert_ne!(code, 3);
}

#[test]
fn a_mask_with_off_near_u64_max_does_not_panic() {
    let (code, got, v) = lens("mask-max", &[b"clean".to_vec()], &[[u64::MAX - 1, 5, 0]]);
    assert_eq!(
        (code, got, &v["masks"]),
        (0, [Some(0); 4], &json!({"bearer": 1}))
    );
}

#[test]
fn two_huge_fail_closed_masks_do_not_overflow_the_total() {
    let masks = [[0, u64::MAX, 2], [5, u64::MAX, 2]];
    let (code, _, v) = lens("mask-huge", &[b"clean".to_vec()], &masks);
    assert_ne!(code, 3);
    assert_eq!(v["mask_bytes"]["fail_closed"], json!(u64::MAX), "{v}");
}

#[test]
fn secrets_nothing_is_joined_across_a_gap() {
    let (k, shape) = (known(), format!("sk-{}", "Ab1".repeat(8)));
    let (a, b) = k.split_at(9);
    for (one, two, want, shapes) in [(a, b, 0, 0), ("abc", shape.as_str(), 2, 1)] {
        let mut e = Entry::new(&format!("gap-{want}"));
        let (sid, at) = (e.open(HttpReq, 0, 0, json!({})), one.len() as u64);
        e.data(sid, 0, 0, one.as_bytes());
        e.gap(sid, GapReason::MemoryGuard, 0, at, 102, Value::Null);
        e.data(sid, at + 101, 0, two.as_bytes());
        e.end(
            sid,
            EndReason::Complete,
            at + 101 + two.len() as u64,
            Value::Null,
        );
        let (code, v) = scan(&[&e.seal()], b"");
        let got = [&v["known_hits"], &v["shape_hits"]].map(|l| l.as_array().map(Vec::len));
        assert_eq!((code, got), (want, [Some(0), Some(shapes)]), "{v}");
    }
}

#[test]
fn secrets_placeholders_are_no_hit_and_real_bodies_are() {
    let (head, tail) = (
        "-----BEGIN RSA PRIVATE KEY-----",
        "-----END RSA PRIVATE KEY-----",
    );
    let (real, pw) = (
        "MIIEowIBAAKCAQEAu1SU1LfVLPHCozMxH2Mo4lgOEePz",
        "Qm7xK2pL9vZt",
    );
    let delta = |p: &str| format!("data: {}\n\n", json!({"type": "x.delta", "delta": p}));
    let pem = |body: &str, nl: &str| format!("{head}{nl}{body}{nl}{tail}");
    let pgp = |body: &str| pem(body, "\n").replace("RSA PRIVATE KEY", "PGP PRIVATE KEY BLOCK");
    let cases: Vec<(String, usize)> = vec![
        ("https://user:[REDACTED]@host/".into(), 0),
        (
            "https://user:****@host/ https://user:<redacted>@host/ :[HIDDEN]@".into(),
            0,
        ),
        (format!("https://user:{pw}@host/"), 1),
        (pem("[REDACTED]", "\n"), 0),
        (pem("[REDACTED]", "\\n"), 0),
        (pem(real, "\n"), 1),
        (pem(&format!("[REDACTED]{real}"), "\n"), 1),
        (pgp("[REDACTED]"), 0),
        (pgp(real), 1),
        (r#""password": "[REDACTED]******""#.into(), 0),
        (format!(r#""password": "{real}""#), 1),
        (format!("{head} \u{2026}[redacted]\u{2026} {tail}"), 0),
        (
            format!("{head} ...[redacted]... \\u2026[redacted]\\u2026 {tail}"),
            0,
        ),
        (format!("{head} \u{2026}{real}\u{2026} {tail}"), 1),
        (pem(&format!("\u{2026}{real}\u{2026}"), "\n"), 1),
    ];
    for (i, (text, hits)) in cases.into_iter().enumerate() {
        let (code, got, _) = lens(&format!("ph{i}"), &[text.into_bytes()], &[]);
        assert_eq!((code, got[1]), (2 * hits as i32, Some(hits)), "case {i}");
    }
    // Split across SSE deltas the joined deltas are judged, so a placeholder is no hit there. The
    // raw stream still holds the SSE framing between the markers, which is no placeholder text:
    // that one `private_key` hit stays a fail (strict on purpose), and only it.
    // (exit, private_key hits on the joined deltas, on the raw stream).
    let sse = |name: &str, a: String, b: String| {
        let (code, v) = scan(
            &[&entry(
                name,
                true,
                &[delta(&a).into(), delta(&b).into()],
                &[],
            )],
            b"",
        );
        let hits = v["shape_hits"].as_array().unwrap();
        let on = |d: bool| {
            let n = hits
                .iter()
                .filter(|h| h["in"].as_str().unwrap().ends_with("/deltas") == d);
            n.count()
        };
        assert!(hits.iter().all(|h| h["kind"] == "private_key"), "{v}");
        (code, on(true), on(false))
    };
    let (a, b) = (format!("{head}\n[RED"), format!("ACTED]\n{tail}"));
    assert_eq!(sse("ph-sse", a, b), (2, 0, 1));
    let (x, y) = real.split_at(20);
    let (a, b) = (format!("{head}\n{x}"), format!("{y}\n{tail}"));
    assert_eq!(sse("ph-sse-real", a, b), (2, 1, 1));
}
