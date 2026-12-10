//! The `check --json` report (seam S6, PRD-08 section 4), its exit code, and the text form with
//! the coverage line (section 5). `why` is one plain line; record text is printed escaped, never raw.

use crate::history;
use crate::input::Input;
use crate::integrity::{self, Check, Outcome, Recount, Res};
use crate::legs;
use crate::secrets::{self, Rules};
use crate::server;
use serde_json::{Map, Value, json};
use std::path::Path;

/// The report as JSON, the exit code, and the text for stderr.
pub struct Report {
    pub json: Value,
    pub exit: u8,
    pub text: String,
}

/// Checks every entry of the input. `now_ns` is set for `--live`; `local` is `--local`, the
/// local entries a server copy is compared with; `known` is what the `secrets` check looks for:
/// the shapes, and the `--known` values when given.
pub fn build(
    input: &Input,
    now_ns: Option<u64>,
    local: Option<&Input>,
    known: &Rules,
    files: Option<&[(String, u64)]>,
) -> Report {
    let is_server = input.kind == "server";
    let (mut exit, mut text, mut entries) = (0u8, String::new(), Vec::new());
    let (mut run, mut all) = (Value::Null, Vec::new());
    for e in &input.entries {
        let f = is_server.then(|| server::read(e, input.server));
        let want = f.as_ref().map(server::wanted).unwrap_or_default();
        let mut o = integrity::check(e, now_ns, &want);
        let mut checks = std::mem::take(&mut o.checks);
        // An empty copy is named only when the server saw no request and no byte of the entry.
        if let Some((requests, offset)) = f.as_ref().and_then(server::empty)
            && let Some(c) = checks
                .iter_mut()
                .find(|c| c.id == "inv1" && c.result == Res::Fail)
        {
            if requests == 0 && offset == 0 {
                (c.result, c.why) = (Res::Named, "the server holds no byte of this entry".into());
            } else {
                c.why = format!(
                    "the server saw {requests} model requests and {offset} bytes of this entry, and its copy holds none"
                );
            }
        }
        if let Some(f) = &f {
            checks.extend(server::checks(e, f, &o, local));
        }
        checks.push(secrets::check(known, e));
        if let (Some(f), Some(c)) = (
            files,
            checks.iter_mut().find(|c| c.id == "subagents_present"),
        ) {
            legs::manifest(c, f, &o.streams, &o.legs.covers);
        }
        let worst = checks.iter().map(|c| c.result).max().unwrap_or(Res::Pass);
        let partial = !o.sealed || input.kind == "live" || o.pruned;
        exit = exit.max(match worst {
            Res::Fail => 2,
            Res::Named => 1,
            _ => u8::from(partial),
        });
        if run.is_null() {
            run = o.start.get("run").cloned().unwrap_or(Value::Null);
        }
        let name = o.entry.clone().unwrap_or_else(|| folder(&e.dir));
        text += &self::text(&name, &o, &checks);
        let mut en = entry(name, &o, &checks);
        en["timeline"] = std::mem::take(&mut o.timeline);
        entries.push(en);
        all.extend(checks);
    }
    let server = is_server.then(|| server::summary(&all));
    let result = ["pass", "named", "fail"][usize::from(exit)];
    let json = json!({"verifier": env!("CARGO_PKG_VERSION"), "input": input.kind, "run": run,
        "result": result, "exit": exit, "entries": entries, "server": server});
    Report { json, exit, text }
}

fn folder(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Model requests written (PRD-01 section 9): what the participant, status and heartbeat show.
fn requests(c: &Recount) -> u64 {
    c.get("http_post").saturating_add(c.get("ws_up_msgs"))
}

/// One S6 entry.
fn entry(name: String, o: &Outcome, checks: &[Check]) -> Value {
    let c = &o.counts;
    let shared = c.json();
    let requests = requests(c);
    let label = match (requests > 0, c.get("native_bytes") > 0) {
        (true, true) => "wire_and_native",
        (true, false) => "wire_only",
        (false, true) => "native_only",
        (false, false) => "none",
    };
    let gaps: Map<String, Value> = c
        .by_reason
        .iter()
        .map(|(r, (n, _, _))| (r.clone(), (*n).into()))
        .collect();
    let counts = json!({"model_requests": requests, "req_whole": c.get("req_whole"),
        "req_holes": c.get("req_holes"), "gaps": gaps, "lost_bytes": c.get("lost_bytes"),
        "lost_unknown": c.get("lost_unknown"), "after_stop_bytes": c.after_stop,
        "mask_failclosed_bytes": c.get("mask_failclosed_bytes"), "off_ms": c.get("off_ms"),
        "tunnels": c.get("tunnels"), "native_files": c.get("native_files"),
        "hosts": shared["hosts"], "tunnel_hosts": shared["tunnel_hosts"], "threads": o.legs.threads.len()});
    // The history check's facts are the S6 `history` object; its verdicts fill the thread rows.
    let hist = checks.iter().find(|k| k.id == "history_complete");
    let verdicts = hist.and_then(|k| k.facts.get("threads"));
    let threads: Vec<Value> = (o.legs.threads.iter())
        .map(|r| {
            let v = r["thread"].as_str().and_then(|t| verdicts?.get(t));
            let mut r = r.clone();
            r["history"] = v.cloned().unwrap_or_default();
            r
        })
        .collect();
    let checks: Vec<Value> = checks
        .iter()
        .map(|k| {
            json!({"id": k.id, "inv": k.inv, "result": k.result.name(), "why": k.why,
            "first": k.first, "facts": k.facts})
        })
        .collect();
    let s = |k: &str| o.start.get(k).cloned().unwrap_or(Value::Null);
    let reason = o.seal.as_ref().map(|s| &s["reason"]);
    json!({"entry": name, "sealed": o.sealed, "seal_reason": reason, "boots": o.boots,
        "connector": s("connector"), "keep": s("keep"), "label": label, "harness_log": o.legs.harness_log,
        "provider_errors": o.legs.provider_errors,
        "bytes": {"raw": o.raw, "compressed": o.compressed, "framing": o.raw.saturating_sub(o.data_bytes)},
        "links": o.links, "checks": checks, "counts": counts, "history": hist.map(|k| &k.facts), "threads": threads})
}

/// The text form of one entry: `why` per warned, failed or named check, then the coverage line.
fn text(name: &str, o: &Outcome, checks: &[Check]) -> String {
    let c = &o.counts;
    let mut t = format!("goalcup-verify: entry {}\n", escaped(name));
    let hist = (checks.iter().find(|k| k.id == "history_complete")).map(history::line);
    for k in checks.iter().filter(|k| k.result >= Res::Warn) {
        t += &format!("  {} {}: {}\n", k.id, k.result.name(), escaped(&k.why));
    }
    if !o.sealed {
        t += "  The entry is not sealed.\n";
    }
    t += &format!(
        "Recorded: {} requests, {} refused by the provider. {} {} Recording off: {} times, {} s.\n",
        requests(c),
        o.legs.refused,
        hist.unwrap_or_default(),
        o.legs.coverage,
        c.off_spans,
        c.get("off_ms") / 1000
    );
    t
}

/// `s` with its control characters and bidi controls escaped, everything else as written.
fn escaped(s: &str) -> String {
    let bidi = |c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let one = |c: char| {
        if c.is_control() || bidi(c) {
            c.escape_unicode().to_string()
        } else {
            c.to_string()
        }
    };
    s.chars().map(one).collect()
}
