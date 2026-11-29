//! The native leg (PRD-09 sections 4 and 5): Codex rollouts, Claude Code transcripts, Gemini CLI
//! chat files and Qwen Code chats read back out of the record's `native` streams, Claude Code
//! agent labels out of its `snapshot` streams, and Kimi Code's per-agent wire files.
//! Bytes are deduped by (path, gen, offset) across boots (PRD-01 section 15 point 5); only lines
//! that end in a newline are parsed, and a hole drops the partial line. Rows carry their session
//! file `path` (U1 allows it, but it can name the participant's folders, so section 7 keeps it out
//! of the output files); otherwise only ids, labels, model names and numbers leave this file.
//! Vendor pages: Codex `protocol.rs` at rust-v0.165.0; Claude Code "Explore the .claude
//! directory" and "Subagents"; Kimi Code `packages/agent-core-v2/docs/wire-manifest.d.ts`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use goalcup_format::{Record, StreamKind};
use serde_json::Value;

use super::hints::{self, Reader};
use super::shapes::{extra, less, model_name, safe_code};
use super::sqlite::{Sets, Used};
use super::{CallRow, Ctx, Kind, Leg, Outcome, Reason, Thread, Tokens};

pub(super) struct NativeLeg {
    /// One per native call, with its Claude Code `requestId` (else `None`).
    pub(super) rows: Vec<(CallRow, Option<String>)>,
    /// Every thread a file, a spawn or a meta snapshot names. Readable (reason `None`) only when it
    /// owns a read session file; the others keep their entry and parent with [`Reason::NoNative`].
    pub(super) threads: Vec<Thread>,
    /// `Some` when any session file named its thread.
    pub(super) children: Option<BTreeMap<String, Vec<String>>>,
    /// The children are delegation task logs and manifests, not calls.
    pub(super) task_logs: bool,
    /// Codex `token_count` repeats (no larger running total), skipped.
    pub(super) repeats_skipped: u64,
    /// Child rollout lines timed before the child's own `session_meta` (copied parent records).
    pub(super) copied_skipped: u64,
    /// Session file lines that are not JSON.
    pub(super) lines_unread: u64,
    /// The Hermes rows lack times or counts: the totals form, not per call.
    pub(super) totals: bool,
    /// Hermes database copies were recorded and none opened.
    pub(super) unreadable: bool,
    /// The Hermes database copy that was read.
    pub(super) set: Option<Used>,
    /// A thread database's session id to its parent id, as the wire names them (Crush, Goose).
    pub(super) parents: BTreeMap<String, String>,
}

/// A Claude Code call: its row, usage counts (largest per member) and `requestId`.
type Msg = (CallRow, BTreeMap<String, u64>, Option<String>);

/// The native sink. No `Debug`: it holds file bytes (PRD-17 VR2).
#[derive(Default)]
pub(super) struct Native {
    streams: HashMap<(u64, u64), Src>,
    files: BTreeMap<(String, u64), File>,
    /// Codex and Qwen Code calls, each whole in one line.
    calls: Vec<CallRow>,
    /// Kimi Code calls, and the parent thread and time each `subagent.spawned` gives a child
    /// thread.
    kimi: Vec<CallRow>,
    spawns: BTreeMap<String, (String, Option<u64>)>,
    /// Claude Code calls by `message.id`.
    msgs: BTreeMap<String, Msg>,
    /// Gemini CLI calls by message `id`, the last copy kept (each message is written twice).
    gemini: BTreeMap<String, CallRow>,
    /// Claude Code agent id to its session and the last `agentType` a meta snapshot gave.
    agents: BTreeMap<String, (String, Option<String>)>,
    /// Hermes database copies, or a thread database's (a connector has one or the other).
    sets: Sets,
    /// Hermes delegation task log paths (plain text, never parsed), and the task indexes each
    /// delegation manifest names, by delegation id.
    tasks: BTreeSet<String>,
    manifests: BTreeMap<String, BTreeSet<u64>>,
    /// Session file lines that are not JSON.
    lines_unread: u64,
}

/// What a stream carries: a session file (path, gen), or a meta snapshot (`None` after a hole).
enum Src {
    File((String, u64)),
    Snap(String, Option<Vec<u8>>),
}

/// A Codex `session_meta`: thread id, parent, depth, `agent_path` label and its time.
struct Meta {
    id: Option<String>,
    parent: Option<String>,
    depth: Option<u32>,
    label: Option<String>,
    at: Option<u64>,
}

/// One generation of a session file: next expected offset, partial line (with the boot of its
/// first byte), and for Codex the `session_meta`, the latest `turn_context` model and effort, the
/// largest running total, the threads it spawned (with the spawn's time) and the lines it skipped.
#[derive(Default)]
struct File {
    codex: bool,
    gemini: bool,
    qwen: bool,
    kimi: bool,
    /// Kimi Code: the time of the last `llm.request`, for the `usage.record` after it.
    asked: Option<u64>,
    /// Gemini: the next line out is line 1 of the file (it starts at offset 0 and no hole came
    /// before it), and the session id that line gave.
    head: bool,
    sid: Option<String>,
    next: u64,
    line: Vec<u8>,
    lboot: u64,
    skip: bool,
    meta: Option<Meta>,
    turn: (Option<String>, Option<String>),
    top: Option<u64>,
    spawned: Vec<(String, Option<u64>)>,
    repeats: u64,
    copied: u64,
}

impl Native {
    /// Takes one record of the boot `ctx` names; reads only `native` and `snapshot` streams.
    pub(super) fn push(&mut self, ctx: &Ctx, rec: &Record) {
        let key = |sid: &u64| (ctx.boot, *sid);
        match rec {
            Record::Open {
                sid, skind, meta, ..
            } => {
                let m: Value = serde_json::from_slice(meta).unwrap_or(Value::Null);
                let Some(p) = m["path"].as_str() else { return };
                let file = (p.to_string(), m["gen"].as_u64().unwrap_or(0));
                let src = match (skind, hints::reader(ctx.connector.as_deref(), p)) {
                    (StreamKind::Native, Some(Reader::HermesTask)) => {
                        self.tasks.insert(file.0);
                        return;
                    }
                    (StreamKind::Snapshot, Some(Reader::ClaudeMeta | Reader::HermesManifest)) => {
                        Src::Snap(file.0, Some(Vec::new()))
                    }
                    (StreamKind::Snapshot, Some(Reader::HermesDb | Reader::ThreadDb)) => {
                        return self.sets.open(key(sid), &m);
                    }
                    (
                        StreamKind::Native,
                        Some(
                            r @ (Reader::CodexRollout
                            | Reader::ClaudeTranscript
                            | Reader::GeminiChat
                            | Reader::QwenChat
                            | Reader::KimiWire),
                        ),
                    ) => {
                        let f = File {
                            codex: r == Reader::CodexRollout,
                            gemini: r == Reader::GeminiChat,
                            qwen: r == Reader::QwenChat,
                            kimi: r == Reader::KimiWire,
                            head: r == Reader::GeminiChat && m["from"].as_u64().unwrap_or(0) == 0,
                            next: m["from"].as_u64().unwrap_or(0),
                            ..File::default()
                        };
                        self.files.entry(file.clone()).or_insert(f);
                        Src::File(file)
                    }
                    _ => return,
                };
                self.streams.insert(key(sid), src);
            }
            Record::Data {
                sid, off, bytes, ..
            } => match self.streams.get_mut(&key(sid)) {
                Some(Src::File(file)) => {
                    let Some(f) = self.files.get_mut(file) else {
                        return;
                    };
                    for (boot, line) in f.data(ctx.boot, *off, bytes) {
                        // A blank line is not an unread one.
                        if line.trim_ascii().is_empty() {
                            continue;
                        }
                        let first = std::mem::take(&mut f.head);
                        let Ok(v) = serde_json::from_slice::<Value>(&line) else {
                            self.lines_unread += 1;
                            continue;
                        };
                        let at = v["timestamp"].as_str().and_then(ts);
                        let row = || {
                            let mut r = CallRow::new(Leg::Native, &ctx.entry, boot, Kind::Call);
                            (r.path, r.wall_start) = (Some(file.0.clone()), at);
                            (r.outcome, r.whole) = (Outcome::Ok, true);
                            r
                        };
                        if f.kimi {
                            let (asked, spawns) = (&mut f.asked, &mut self.spawns);
                            self.kimi.extend(kimi(asked, spawns, &file.0, &v, row));
                        } else if f.gemini {
                            // Line 1 gives the session id (later lines carry message ids).
                            if first {
                                f.sid = id_at(&v, "/sessionId");
                            } else if let Some((id, r)) = gemini(&v, row) {
                                self.gemini.insert(id, r);
                            }
                        } else if f.codex {
                            self.calls.extend(f.rollout(&v, at, row));
                        } else if f.qwen {
                            self.calls.extend(qwen(&v, row));
                        } else {
                            claude(&mut self.msgs, &v, at, row);
                        }
                    }
                }
                Some(Src::Snap(_, buf)) => match buf {
                    Some(b) if *off == b.len() as u64 => b.extend_from_slice(bytes),
                    _ => *buf = None,
                },
                None => self.sets.data(key(sid), *off, bytes),
            },
            // A hole in a session file shows in `data` by its offset; a snapshot is dropped here.
            Record::Gap { sid, lost, .. } if *lost != 1 => {
                self.sets.gap(key(sid));
                if let Some(Src::Snap(_, buf)) = self.streams.get_mut(&key(sid)) {
                    *buf = None;
                }
            }
            Record::End { sid, .. } => {
                let Some(Src::Snap(path, Some(buf))) = self.streams.remove(&key(sid)) else {
                    return;
                };
                let v = serde_json::from_slice(&buf).unwrap_or(Value::Null);
                if hints::reader(ctx.connector.as_deref(), &path) == Some(Reader::HermesManifest) {
                    // Keyed by the folder, as the task logs are (else the delegation id).
                    let d = hermes_dir(&path).or_else(|| id_at(&v, "/delegation_id"));
                    let n = v["task_count"].as_u64().unwrap_or(0);
                    let mut all: BTreeSet<u64> = v["tasks"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|t| t["index"].as_u64())
                        .collect();
                    // A list with no usable index still names `task_count` tasks.
                    if all.is_empty() {
                        all = (0..n).collect();
                    }
                    if let Some(d) = d {
                        self.manifests.entry(d).or_default().extend(all);
                    }
                } else if let (Some(id), Some(session), _) = claude_thread(&path) {
                    // A later snapshot that gives no `agentType` keeps the earlier one.
                    let a = self.agents.entry(id).or_insert((session, None));
                    a.1 = id_at(&v, "/agentType").or(a.1.take());
                }
            }
            _ => {}
        }
    }

    /// The native rows, threads and children of the entry. A file that names no thread keeps its
    /// rows, with `thread` `None`, so no native call leaves the count.
    pub(super) fn finish(self, ctx: &Ctx) -> NativeLeg {
        let (h, parents) = match hints::thread_db(ctx.connector.as_deref()) {
            Some(spec) => (Default::default(), self.sets.links(&spec)),
            None => {
                let h = self.sets.finish(&ctx.entry, ctx.first, ctx.segment > 0);
                (h.unwrap_or_default(), BTreeMap::new())
            }
        };
        let (mut owner, mut threads) = (HashMap::new(), BTreeMap::new());
        let mut kids: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let (mut repeats_skipped, mut copied_skipped) = (0, 0);
        let named = |id: &String| Thread {
            reason: Some(Reason::NoNative),
            ..Thread::new(id)
        };
        // Gemini files as (id, parent), and the main chats among them with the 8-hex suffix of
        // their file stem, to resolve a parent folder.
        let gem: BTreeMap<(String, u64), _> = (self.files.iter())
            .filter(|(_, f)| f.gemini)
            .map(|(k, f)| (k.clone(), gemini_thread(&k.0, f.sid.as_deref())))
            .collect();
        let mut mains: BTreeMap<String, Option<String>> = BTreeMap::new();
        for ((p, _), (id, parent)) in &gem {
            if let (Some(id), None) = (id, parent) {
                mains.insert(id.clone(), gemini_suffix(p));
            }
        }
        for ((path, rev), f) in self.files {
            repeats_skipped += f.repeats;
            copied_skipped += f.copied;
            let (id, parent, depth, label) = match f.meta {
                Some(m) => {
                    let depth = m.depth.or(m.parent.is_none().then_some(0));
                    (m.id.or_else(|| file_uuid(&path)), m.parent, depth, m.label)
                }
                None if f.codex => (file_uuid(&path), None, None, None),
                None if f.qwen => {
                    let (id, parent, depth) = qwen_thread(&path);
                    (id, parent, depth, None)
                }
                None if f.kimi => {
                    let (id, parent, depth) = kimi_thread(&path);
                    // A spawn record's parent agent wins; past `main`, the depth is unknown.
                    let spawn = id
                        .as_ref()
                        .and_then(|i| self.spawns.get(i))
                        .map(|s| s.0.clone());
                    let depth = match &spawn {
                        Some(p) if Some(p) != parent.as_ref() => p.ends_with("/main").then_some(1),
                        _ => depth,
                    };
                    (id, spawn.or(parent), depth, None)
                }
                None if f.gemini => {
                    let (id, parent) = gem[&(path.clone(), rev)].clone();
                    // The folder is a main's full session id, or the id a main file's name ends in.
                    let hit = |p: &String| {
                        let by = |(i, s): &(&String, &Option<String>)| {
                            *i == p || s.as_deref().is_some_and(|s| p.starts_with(s))
                        };
                        let mut it = mains.iter().filter(by);
                        let m = it.next()?;
                        it.next().is_none().then(|| m.0.clone())
                    };
                    // Depth is known only for a main (0) and a child of a main (1).
                    let main = parent.as_ref().and_then(hit);
                    let depth = if parent.is_none() {
                        Some(0)
                    } else {
                        main.as_ref().map(|_| 1)
                    };
                    (id, main.or(parent), depth, None)
                }
                None => {
                    let (id, parent, depth) = claude_thread(&path);
                    (id, parent, depth, None)
                }
            };
            let Some(id) = id else { continue };
            if let Some(p) = &parent {
                kids.entry(p.clone()).or_default().insert(id.clone());
            }
            // A spawn before the entry is an earlier entry's: its child is named by its own file.
            let new = f.spawned.into_iter().filter(|(_, at)| !ctx.before(*at));
            kids.entry(id.clone())
                .or_default()
                .extend(new.map(|(c, _)| c));
            let t = threads.entry(id.clone()).or_insert_with(|| named(&id));
            t.reason = None;
            (t.parent, t.depth) = (t.parent.take().or(parent.clone()), t.depth.or(depth));
            t.label = t.label.take().or(label);
            // Keyed by path: after a source_changed generation, older rows take the newest one's.
            owner.insert(path, (id, parent));
        }
        // A Kimi Code child a spawn of this entry names, with or without a file of its own. An
        // earlier entry's spawn still gives a child's parent above, but names no child.
        for (c, (p, at)) in &self.spawns {
            if !ctx.before(*at) {
                kids.entry(p.clone()).or_default().insert(c.clone());
            }
        }
        for (id, (session, label)) in self.agents {
            let t = threads.entry(id.clone()).or_insert_with(|| named(&id));
            (t.label, t.depth) = (label.or(t.label.take()), t.depth.or(Some(1)));
            kids.entry(session).or_default().insert(id);
        }
        // Hermes: a task log is a readable thread under its delegation (depth 1); a task only a
        // manifest names is a child with no thread of its own (created below, `NoNative`).
        let hermes = !self.tasks.is_empty() || !self.manifests.is_empty();
        let task_id = |d: &str, n: u64| format!("{d}/task-{n}");
        for path in &self.tasks {
            let Some((d, n)) = hermes_task(path) else {
                continue;
            };
            let id = task_id(&d, n);
            let t = threads.entry(id.clone()).or_insert_with(|| named(&id));
            (t.reason, t.parent, t.depth) = (None, Some(d.clone()), Some(1));
            kids.entry(d).or_default().insert(id);
        }
        for (d, ns) in &self.manifests {
            for &n in ns {
                kids.entry(d.clone()).or_default().insert(task_id(d, n));
            }
        }
        // A thread only a spawn or a meta snapshot names still gets its entry and parent.
        for (p, cs) in &kids {
            for c in cs {
                let t = threads.entry(c.clone()).or_insert_with(|| named(c));
                t.parent.get_or_insert_with(|| p.clone());
            }
        }
        // A model of `<synthetic>` or an all-zero usage is not a call.
        let claude = self.msgs.into_values().filter_map(|(r, c, rid)| {
            let real = r.model.as_deref() != Some("<synthetic>") && c.values().any(|&n| n > 0);
            let (tokens, extra) = split(c, CLAUDE);
            real.then_some((CallRow { tokens, extra, ..r }, rid))
        });
        let own = self.calls.into_iter().chain(self.kimi);
        let plain = own.chain(self.gemini.into_values());
        let all = plain.map(|r| (r, None)).chain(claude);
        let rows = all.map(|(r, rid)| {
            let (thread, parent) = r.path.as_ref().and_then(|p| owner.get(p)).cloned().unzip();
            let (parent, wall_end) = (parent.flatten(), r.wall_end.or(r.wall_start));
            let r = CallRow {
                thread,
                parent,
                wall_end,
                ..r
            };
            (r, rid)
        });
        kids.retain(|_, v| !v.is_empty());
        let list = |(k, v): (String, BTreeSet<String>)| (k, v.into_iter().collect());
        let children = if !owner.is_empty() || hermes {
            // state.db children are the same subagents under other ids: the task files win.
            if !hermes {
                for (k, v) in h.children {
                    kids.entry(k).or_default().extend(v);
                }
            }
            Some(kids.into_iter().map(list).collect())
        } else {
            (!h.threads.is_empty()).then_some(h.children)
        };
        NativeLeg {
            rows: rows.chain(h.rows.into_iter().map(|r| (r, None))).collect(),
            children,
            task_logs: hermes,
            threads: threads.into_values().chain(h.threads).collect(),
            repeats_skipped,
            copied_skipped,
            lines_unread: self.lines_unread,
            totals: h.totals,
            unreadable: h.unreadable,
            set: h.set,
            parents,
        }
    }
}

impl File {
    fn hole(&mut self) {
        self.head = false;
        self.line.clear();
        self.skip = true;
    }

    /// Takes a piece at file offset `off`: trims bytes already seen, drops the partial line after
    /// a hole, and returns the lines it completes with the boot of their first byte.
    fn data(&mut self, b: u64, off: u64, bytes: &[u8]) -> Vec<(u64, Vec<u8>)> {
        let end = off.saturating_add(bytes.len() as u64);
        if end <= self.next {
            return Vec::new();
        }
        let mut piece = &bytes[usize::try_from(self.next.saturating_sub(off)).unwrap_or(0)..];
        if off > self.next {
            self.hole();
        }
        self.next = end;
        if self.skip {
            let Some(i) = piece.iter().position(|&c| c == b'\n') else {
                return Vec::new();
            };
            (piece, self.skip) = (&piece[i + 1..], false);
        }
        let mut out = Vec::new();
        for part in piece.split_inclusive(|&c| c == b'\n') {
            if self.line.is_empty() {
                self.lboot = b;
            }
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                out.push((self.lboot, std::mem::take(&mut self.line)));
            }
        }
        out
    }

    /// One Codex `RolloutLine` (`timestamp`, `type`, `payload`) timed `at`; `Some` for a call. In
    /// a child file, lines timed before its own `session_meta` are copied parent records: skipped
    /// and counted.
    fn rollout(
        &mut self,
        v: &Value,
        at: Option<u64>,
        row: impl FnOnce() -> CallRow,
    ) -> Option<CallRow> {
        let p = &v["payload"];
        let child = self.meta.as_ref().filter(|m| m.parent.is_some());
        let copied = child.is_some_and(|m| at.zip(m.at).is_some_and(|(a, s)| a < s));
        match (v["type"].as_str()?, p["type"].as_str()) {
            ("session_meta", _) if self.meta.is_none() => {
                let s = |k: &str| id_at(p, &format!("/source/subagent/thread_spawn/{k}"));
                let d = p.pointer("/source/subagent/thread_spawn/depth");
                self.meta = Some(Meta {
                    id: id_at(p, "/id"),
                    parent: s("parent_thread_id"),
                    depth: d.and_then(|d| d.as_u64()?.try_into().ok()),
                    label: s("agent_path"),
                    at,
                });
            }
            _ if copied => self.copied += 1,
            ("turn_context", _) => {
                self.turn = (model_name(p.get("model")), safe_code(p.get("effort")))
            }
            ("event_msg", Some("token_count")) => {
                let total = p
                    .pointer("/info/total_token_usage/total_tokens")?
                    .as_u64()?;
                let last = p.pointer("/info/last_token_usage")?.as_object()?;
                // A repeat with the same or a smaller running total is no new call.
                if Some(total) <= self.top {
                    self.repeats += 1;
                    return None;
                }
                self.top = Some(total);
                let (model, effort) = self.turn.clone();
                let (mut tokens, extra) = split(extra(last, &[]), CODEX);
                tokens.input = less(tokens.input, tokens.cached);
                return Some(CallRow {
                    model,
                    effort,
                    tokens,
                    extra,
                    ..row()
                });
            }
            ("event_msg", Some("item_completed")) => {
                let item = &p["item"];
                if item["type"] == "CollabAgentToolCall" && item["tool"] == "spawn_agent" {
                    let ids = item["receiver_thread_ids"].as_array().into_iter().flatten();
                    self.spawned
                        .extend(ids.filter_map(|i| Some((hints::id(i.as_str()?)?, at))));
                }
            }
            _ => {}
        }
        None
    }
}

/// One Claude Code transcript line timed `at`: an `assistant` line is part of the call its
/// `message.id` names, whose usage it repeats; per member, the largest value wins.
fn claude(
    msgs: &mut BTreeMap<String, Msg>,
    v: &Value,
    at: Option<u64>,
    row: impl FnOnce() -> CallRow,
) -> Option<()> {
    let m = (v["type"] == "assistant").then_some(&v["message"])?;
    let c = extra(m["usage"].as_object()?, &[]);
    let (r, have, id) = msgs
        .entry(id_at(m, "/id")?)
        .or_insert_with(|| (row(), BTreeMap::new(), None));
    for (k, n) in c {
        let e = have.entry(k).or_insert(n);
        *e = (*e).max(n);
    }
    (r.wall_start, *id) = (r.wall_start.max(at), id.take().or(id_at(v, "/requestId")));
    r.model = model_name(m.get("model")).or(r.model.take());
    Some(())
}

/// One Gemini CLI chat line: a `gemini` message with `tokens` is a call, by its message `id`.
/// User, `$set`, `$patch` and `$rewindTo` lines are not. The counts are split as the wire's
/// `usageMetadata` is: input less the cached part, output with the thoughts.
fn gemini(v: &Value, row: impl FnOnce() -> CallRow) -> Option<(String, CallRow)> {
    let t = (v["type"] == "gemini").then_some(&v["tokens"])?;
    let n = |k: &str| t[k].as_u64();
    let (cached, thoughts) = (n("cached"), n("thoughts"));
    let tokens = Tokens {
        input: less(Some(n("input")?), cached),
        cached,
        cache_write: None,
        output: n("output").map(|o| o.saturating_add(thoughts.unwrap_or(0))),
        reasoning: thoughts,
    };
    let id = id_at(v, "/id")?;
    let r = CallRow {
        tokens,
        model: model_name(v.get("model")),
        ..row()
    };
    Some((id, r))
}

/// One Qwen Code chat row: an `assistant` row with `usageMetadata` is one call. The
/// prompt count includes the cached part, which is taken out of `input`. Unlike the Gemini shape,
/// `output` is `candidatesTokenCount` alone: Qwen copies the chat `completion_tokens`, reasoning
/// included, into it (measured: total = prompt + candidates, candidates = wire output).
fn qwen(v: &Value, row: impl FnOnce() -> CallRow) -> Option<CallRow> {
    let u = (v["type"] == "assistant").then_some(&v["usageMetadata"])?;
    let (mut tokens, extra) = split(extra(u.as_object()?, &[]), QWEN);
    tokens.input = less(tokens.input, tokens.cached);
    Some(CallRow {
        model: model_name(v.get("model")),
        tokens,
        extra,
        ..row()
    })
}

/// One Kimi Code wire line (flat: `type`, `agentId`, `time` in epoch ms) of the agent file at
/// `path`. An `llm.request` keeps its time for the `usage.record` after it, which is one call
/// that starts at the request and ends at the record (the wire join pairs by the end); a line
/// another agent's id names is not this file's. A `subagent.spawned` gives the child's
/// parent agent (`parentAgentId`, else this file's agent) and its time. Ids, model, times and
/// numbers only.
fn kimi(
    asked: &mut Option<u64>,
    spawns: &mut BTreeMap<String, (String, Option<u64>)>,
    path: &str,
    v: &Value,
    row: impl FnOnce() -> CallRow,
) -> Option<CallRow> {
    let (sid, name) = kimi_agent(path)?;
    let time = v["time"].as_u64().and_then(|t| t.checked_mul(1_000_000));
    let mine = id_at(v, "/agentId").is_none_or(|a| a == name);
    match v["type"].as_str()? {
        "llm.request" if mine => *asked = time,
        "usage.record" if mine => {
            let n = |k: &str| v["usage"][k].as_u64();
            let tokens = Tokens {
                input: n("inputOther"),
                cached: n("inputCacheRead"),
                cache_write: n("inputCacheCreation"),
                output: n("output"),
                reasoning: None,
            };
            return Some(CallRow {
                model: model_name(v.get("model")),
                tokens,
                wall_start: asked.take().or(time),
                wall_end: time,
                ..row()
            });
        }
        "subagent.spawned" => {
            let at = |a: &str| hints::id(&format!("{sid}/{a}"));
            let by = id_at(v, "/parentAgentId").unwrap_or_else(|| name.to_string());
            spawns.insert(at(&id_at(v, "/subagentId")?)?, (at(&by)?, time));
        }
        _ => {}
    }
    None
}

/// Usage member names per the token table: input, cached, cache write, output, reasoning.
const CODEX: [&str; 5] = [
    "input_tokens",
    "cached_input_tokens",
    "",
    "output_tokens",
    "reasoning_output_tokens",
];
const QWEN: [&str; 5] = [
    "promptTokenCount",
    "cachedContentTokenCount",
    "",
    "candidatesTokenCount",
    "thoughtsTokenCount",
];
const CLAUDE: [&str; 5] = [
    "input_tokens",
    "cache_read_input_tokens",
    "cache_creation_input_tokens",
    "output_tokens",
    "",
];

/// The five numbers by member name per the token table ("" for one the source never gives), the
/// rest as `extra`.
fn split(mut c: BTreeMap<String, u64>, names: [&str; 5]) -> (Tokens, BTreeMap<String, u64>) {
    let [input, cached, cache_write, output, reasoning] = names.map(|n| c.remove(n));
    let tokens = Tokens {
        input,
        cached,
        cache_write,
        output,
        reasoning,
    };
    (tokens, c)
}

/// An id or label at a JSON pointer (see [`hints::id`]).
fn id_at(v: &Value, ptr: &str) -> Option<String> {
    hints::id(v.pointer(ptr)?.as_str()?)
}

/// The Claude Code thread of a transcript or meta path `<row>:<p>/…`: (id, parent, depth). A file
/// `agent-<id>…` at any depth under `<session>/subagents/` (workflow agents included) is that
/// agent, a child of the session; any other file is a thread of its own, named by its stem
/// before the first dot (a main transcript `<p>/<session>.jsonl`, depth 0, or a set-aside copy).
fn claude_thread(path: &str) -> (Option<String>, Option<String>, Option<u32>) {
    let rel = path.split_once(':').map_or(path, |p| p.1);
    let parts: Vec<&str> = rel.split('/').collect();
    let (dirs, file) = parts.split_at(parts.len() - 1);
    let stem = file[0].split('.').next().unwrap_or_default();
    let session = dirs.windows(2).find(|w| w[1] == "subagents").map(|w| w[0]);
    match (session, stem.strip_prefix("agent-")) {
        (Some(s), Some(id)) => (hints::id(id), hints::id(s), Some(1)),
        _ => (hints::id(stem), None, (dirs.len() == 1).then_some(0)),
    }
}

/// The Gemini CLI thread of a chat path `…/chats/…`: (id, parent). The parent link comes from the
/// file path layout (Gemini CLI `chatRecordingService.ts`, `session-management.md`):
/// `chats/session-<time>-<8 hex>.jsonl` is a main thread (id: line 1's `sessionId`, else the
/// stem); `chats/<parent session id>/<subagent session id>.jsonl` is a subagent of that session.
/// When the record holds no such file (pruned, a hole) the wire threads stay and the entry is
/// reported as before.
fn gemini_thread(path: &str, sid: Option<&str>) -> (Option<String>, Option<String>) {
    let rel = path.split_once(':').map_or(path, |p| p.1);
    let parts: Vec<&str> = rel.split('/').collect();
    let stem = |f: &str| f.strip_suffix(".jsonl").and_then(hints::id);
    let (Some(i), Some(file)) = (parts.iter().position(|&p| p == "chats"), parts.last()) else {
        return (None, None);
    };
    match parts.get(i + 1).filter(|_| i + 2 < parts.len()) {
        Some(dir) => (stem(file), hints::id(dir)),
        None => (sid.and_then(hints::id).or_else(|| stem(file)), None),
    }
}

/// The Qwen Code thread of a chat path `chats:<cwd>/…`: (id, parent, depth), from the path alone
/// (docs/harnesses/qwen-cli.md section 4, as measured in a recorded run).
/// `<cwd>/chats/<session id>.jsonl` is a main thread (depth 0);
/// `<cwd>/subagents/<session id>/agent-<id>.jsonl` is subagent `<id>`, a child of that session
/// (depth 1). The rows of a subagent file carry the parent's `sessionId`, so no row names the
/// thread. Any other file names no thread; its calls are kept with none.
fn qwen_thread(path: &str) -> (Option<String>, Option<String>, Option<u32>) {
    let rel = path.split_once(':').map_or(path, |p| p.1);
    let (dirs, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    let stem = file.strip_suffix(".jsonl").unwrap_or_default();
    match dirs.split('/').collect::<Vec<_>>()[..] {
        [.., "subagents", s] => match stem.strip_prefix("agent-") {
            Some(id) => (hints::id(id), hints::id(s), Some(1)),
            None => (None, None, None),
        },
        [.., "chats"] => (hints::id(stem), None, Some(0)),
        _ => (None, None, None),
    }
}

/// The (session, agent name) of a Kimi Code wire path
/// `wire:<workspace>/<session>/agents/<name>/wire.jsonl` (Kimi Code "Data locations").
fn kimi_agent(path: &str) -> Option<(&str, &str)> {
    let rel = path.split_once(':').map_or(path, |p| p.1);
    let parts: Vec<&str> = rel.split('/').collect();
    match parts[..] {
        [.., sid, "agents", name, "wire.jsonl"] => Some((sid, name)),
        _ => None,
    }
}

/// The Kimi Code thread of a wire path: (`<session>/<name>`, parent, depth). `main` is the root
/// (depth 0); an `agent-<n>` is a subagent of the session's `main` (depth 1). A
/// `subagent.spawned` record can name another parent agent (custom agents may nest).
fn kimi_thread(path: &str) -> (Option<String>, Option<String>, Option<u32>) {
    let Some((sid, name)) = kimi_agent(path) else {
        return (None, None, None);
    };
    let id = |n: &str| hints::id(&format!("{sid}/{n}"));
    match name {
        "main" => (id(name), None, Some(0)),
        n if n.starts_with("agent-") => (id(n), id("main"), Some(1)),
        n => (id(n), None, None),
    }
}

/// The Hermes delegation folder of a path `<row>:<…>/<delegation>/<file>`.
fn hermes_dir(path: &str) -> Option<String> {
    let rel = path.split_once(':').map_or(path, |p| p.1);
    hints::id(rel.rsplit('/').nth(1)?)
}

/// The Hermes subagent of a task log path `delegation:<…>/<delegation>/task-<n>.log`:
/// (delegation id, task index). Hermes `tools/delegation_live_log.py`.
fn hermes_task(path: &str) -> Option<(String, u64)> {
    let n = path
        .rsplit('/')
        .next()?
        .strip_prefix("task-")?
        .strip_suffix(".log")?;
    Some((hermes_dir(path)?, n.parse().ok()?))
}

/// The 8 hex digits that end a main Gemini chat file stem (the start of its session id).
fn gemini_suffix(path: &str) -> Option<String> {
    let s = path.strip_suffix(".jsonl")?.rsplit('-').next()?;
    (s.len() == 8 && s.bytes().all(|c| c.is_ascii_hexdigit())).then(|| s.to_string())
}

/// The thread UUID that ends a Codex rollout file name, for a file read with no `session_meta`.
fn file_uuid(path: &str) -> Option<String> {
    let stem = path.strip_suffix(".jsonl")?;
    let u = stem.get(stem.len().checked_sub(36)?..)?;
    let hex = u.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-');
    (hex && u.matches('-').count() == 4).then(|| u.to_string())
}

/// An RFC 3339 UTC time (`Z`, optional fraction) as ns since the Unix epoch.
pub(super) fn ts(s: &str) -> Option<u64> {
    let num = |x: &str| {
        x.parse::<i64>()
            .ok()
            .filter(|_| x.bytes().all(|c| c.is_ascii_digit()))
    };
    let (date, time) = s.strip_suffix('Z')?.split_once('T')?;
    let (hms, frac) = time.split_once('.').unwrap_or((time, "0"));
    let f: Option<Vec<i64>> = date.split('-').chain(hms.split(':')).map(num).collect();
    let [y, m, d, h, mi, se] = f?[..] else {
        return None;
    };
    let ok = (1970..=2200).contains(&y)
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
        && h < 24
        && mi < 60
        && se <= 60;
    let ns = num(frac).filter(|_| ok && frac.len() <= 9)? * 10i64.pow(9 - frac.len() as u32);
    // Days from civil (H. Hinnant): years start in March, eras of 400 years.
    let y = if m <= 2 { y - 1 } else { y };
    let (era, mp) = (y.div_euclid(400), (m + 9) % 12);
    let yoe = y - era * 400;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + d - 1;
    let secs = (((days - 719_468) * 24 + h) * 60 + mi) * 60 + se;
    u64::try_from(secs * 1_000_000_000 + ns).ok()
}
