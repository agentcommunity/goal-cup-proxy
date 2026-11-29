//! Seam U1 (PRD-09): the usage call table, one row per model call, and the `usage` subcommand.
//!
//! [`Calls`] takes every record of an entry in order and gives the [`CallTable`]: the wire leg
//! (`wire.rs`), the native leg (`native.rs`, by the connector's reader in `hints.rs`) and the join.
//! Build rows, threads and tables from [`CallRow::new`], [`Thread::new`] or
//! [`CallTable::default`], never a full struct literal, so a field added later breaks no caller.
//! Wall times are ns since the Unix epoch (LINK `wall_ns`); a token count of `None` means not said.

mod hints;
mod native;
mod out;
mod rpc;
mod shapes;
mod sqlite;
mod sse;
mod wire;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use goalcup_format::Record;
use serde_json::Value;

/// Which log a row comes from, the wire or the harness's own session log; also `usage_from`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leg {
    #[default]
    Wire,
    Native,
}

/// What a row is (section 3): a model `Call`, a `Warmup` (`generate: false`), an `Interrupt`, or
/// `Other` POST to a listed host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Call,
    Warmup,
    Interrupt,
    Other,
}

/// How a call ended (PRD-09 section 3); `code` is a safe error code token, never run text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    RateLimited {
        status: Option<u16>,
        code: Option<String>,
    },
    Error {
        status: Option<u16>,
        code: Option<String>,
    },
    /// The client interrupted it.
    Cancelled,
    /// No terminal event in the record and no named cause.
    #[default]
    Unknown,
}

impl Outcome {
    /// PRD-08's "error": true for `RateLimited` and `Error` only.
    pub fn is_error(&self) -> bool {
        matches!(self, Outcome::RateLimited { .. } | Outcome::Error { .. })
    }
}

/// The join result of one call (PRD-09 sections 5 and 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// A wire call and a native call of the same call.
    Matched,
    /// The harness made it; the wire has no `ok` copy.
    NativeOnly,
    /// On the wire with no harness entry (refused retries, side calls, auxiliary threads).
    WireOnly,
    /// An `ok` wire call of a harness with a wire thread hint whose request carries none.
    Unattributed,
}

/// The `conn` meta `kind`, else the `start` hosts' (section 7); `Other` for participant and config.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    Provider,
    Gateway,
    Vendor,
    Other,
}

/// The wire shape the request path picks (PRD-09 sections 3 and 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Responses,
    Anthropic,
    Chat,
    Gemini,
}

/// How a wire call travelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Http,
    Ws,
}

/// What the native leg gives: per-call rows with times, per-session totals, or none (PRD-08 3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeForm {
    PerCall,
    Totals,
    None,
}

/// Why a native leg is not readable (PRD-09 section 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// No reader for this connector's session format.
    NoReader,
    /// No database copy opened, even after the WAL repair.
    SnapshotUnreadable,
    /// A reader found zero native calls while the wire had calls, or while native streams were
    /// read or a model host was named not on the wire.
    NoNative,
}

/// The five token numbers of one call, `None` meaning not said (never 0): input not read from a
/// cache, `cached` input, `cache_write` input, `output` (reasoning included) and its `reasoning`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    pub input: Option<u64>,
    pub cached: Option<u64>,
    pub cache_write: Option<u64>,
    pub output: Option<u64>,
    pub reasoning: Option<u64>,
}

/// One wire request (call, warm-up, interrupt, other) or native call; wire-only fields are `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallRow {
    pub leg: Leg,
    /// The entry id, `e` and 16 hex.
    pub entry: String,
    pub boot: u64,
    /// The request stream id.
    pub sid: Option<u64>,
    /// The session file path.
    pub path: Option<String>,
    /// The WebSocket message number on its stream.
    pub msg: Option<u64>,
    pub thread: Option<String>,
    pub parent: Option<String>,
    pub wall_start: Option<u64>,
    /// For a wire call, the reply's end.
    pub wall_end: Option<u64>,
    pub host: Option<String>,
    pub host_kind: Option<HostKind>,
    pub shape: Option<Shape>,
    pub via: Option<Via>,
    pub kind: Kind,
    pub outcome: Outcome,
    /// A safe reason token beside `outcome`, such as a `response.incomplete` reason.
    pub detail: Option<String>,
    /// The request, the reply and, for WebSocket, the message ended `complete` with no GAP.
    pub whole: bool,
    /// The model the reply named, else the requested one.
    pub model: Option<String>,
    /// The request body's `model`.
    pub model_requested: Option<String>,
    pub effort: Option<String>,
    pub tokens: Tokens,
    /// Other numeric usage members whose name ends in `tokens`, `Tokens` or `TokenCount`.
    pub extra: BTreeMap<String, u64>,
    /// The leg counted for this call, never both: a merged total sums rows where this is `Some`.
    pub usage_from: Option<Leg>,
    pub join: Option<Join>,
}

impl CallRow {
    /// A row with every optional field empty, `outcome` `Unknown`, `whole` false.
    pub fn new(leg: Leg, entry: impl Into<String>, boot: u64, kind: Kind) -> Self {
        Self {
            leg,
            entry: entry.into(),
            boot,
            kind,
            ..Self::default()
        }
    }
}

/// One agent or subagent thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub id: String,
    pub parent: Option<String>,
    /// The harness's own agent label; bounded, printable.
    pub label: Option<String>,
    pub depth: Option<u32>,
    /// Native calls read for this thread.
    pub native_calls: u64,
    /// The harness's own call total where it keeps one.
    pub native_total: Option<u64>,
    /// Native calls with no `ok` wire copy.
    pub native_only: u64,
    /// Native calls after this time (the database copy's time) are not known.
    pub native_until: Option<u64>,
    /// The harness's own per-session token totals where it keeps them (Hermes `sessions`); never
    /// on the call rows, which keep the wire usage.
    pub native_tokens: Tokens,
    /// The session began before this entry: `native_tokens` are whole-session values spanning
    /// earlier entries, kept for the run rollup and left out of this entry's `tokens.native`.
    pub resumed: bool,
    /// Why the native leg is not readable; `None` means readable.
    pub reason: Option<Reason>,
}

impl Thread {
    /// True when the native leg was read.
    pub fn readable(&self) -> bool {
        self.reason.is_none()
    }

    /// A thread with nothing read: not readable, [`Reason::NoReader`].
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            parent: None,
            label: None,
            depth: None,
            native_calls: 0,
            native_total: None,
            native_only: 0,
            native_until: None,
            native_tokens: Tokens::default(),
            resumed: false,
            reason: Some(Reason::NoReader),
        }
    }
}

/// The call table of one entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallTable {
    pub rows: Vec<CallRow>,
    /// The threads read.
    pub threads: Vec<Thread>,
    /// Parent thread id to its children; `None` when no parentage was read (independent of
    /// `reason`), and then `subagents_present` skips.
    pub children: Option<BTreeMap<String, Vec<String>>>,
    /// The children come from task logs and manifests: shown by their logs, not tied to calls.
    pub task_logs: bool,
    /// Why the native leg is not readable; `None` means readable.
    pub reason: Option<Reason>,
    pub native_form: NativeForm,
    /// The database copy the native leg was read from (Hermes): its `set` as `<boot>.<n>`, its
    /// time (native calls after it are not known) and whether the harness had exited.
    pub db_set: Option<String>,
    pub native_until: Option<u64>,
    pub harness_exited: Option<bool>,
    /// Calls that fell back to the time join.
    pub joined_by_time: u64,
    /// Codex `token_count` repeats skipped (no larger running total; PRD-09 section 4).
    pub repeats_skipped: u64,
    /// Child rollout lines skipped as copied parent records (timed before the child's own
    /// `session_meta`).
    pub copied_skipped: u64,
    /// Native file lines that are not JSON, not read.
    pub lines_unread: u64,
    /// From the `start` event, the entry of the last PART, and whether a `seal` event was read.
    pub run: Option<String>,
    pub entry: String,
    pub connector: Option<String>,
    pub harness_version: Option<String>,
    /// From the `start` event: the parsed build and the `[[versions]]` row the recorder applied.
    pub harness_semver: Option<String>,
    pub version_row: Option<String>,
    /// The build the connector's native reader was last checked on (its `checked` key).
    pub native_checked_on: Option<String>,
    pub sealed: bool,
    /// Listed hosts the harness reached through a tunnel (host, reason, connections): their calls
    /// are not on the wire.
    pub not_on_wire: Vec<(String, String, u64)>,
}

impl Default for CallTable {
    /// The table of an entry with no reader: [`Reason::NoReader`], children not read.
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            threads: Vec::new(),
            children: None,
            task_logs: false,
            reason: Some(Reason::NoReader),
            native_form: NativeForm::None,
            db_set: None,
            native_until: None,
            harness_exited: None,
            joined_by_time: 0,
            repeats_skipped: 0,
            copied_skipped: 0,
            lines_unread: 0,
            run: None,
            entry: String::new(),
            connector: None,
            harness_version: None,
            harness_semver: None,
            version_row: None,
            native_checked_on: None,
            sealed: false,
            not_on_wire: Vec::new(),
        }
    }
}

impl CallTable {
    /// True when the native leg was read.
    pub fn readable(&self) -> bool {
        self.reason.is_none()
    }
}

/// A host kind by its record name.
fn host_kind(s: Option<&str>) -> Option<HostKind> {
    match s? {
        "provider" => Some(HostKind::Provider),
        "gateway" => Some(HostKind::Gateway),
        "vendor" => Some(HostKind::Vendor),
        "other" => Some(HostKind::Other),
        _ => None,
    }
}

/// What the sink knows of the boot being read: entry, boot, wall base and the `start` event.
#[derive(Debug, Default)]
struct Ctx {
    entry: String,
    connector: Option<String>,
    run: Option<String>,
    harness_version: Option<String>,
    harness_semver: Option<String>,
    version_row: Option<String>,
    sealed: bool,
    boot: u64,
    /// The `start` event's `segment`: 0 for `start`, then 1, 2 for each `continue`.
    segment: u64,
    /// The wall ns of the entry's first PART.
    first: Option<u64>,
    /// (wall_ns, mono_ns) of the last PART or LINK of this boot.
    base: Option<(u64, u64)>,
    /// The `start` event's hosts and kinds, wildcards as given.
    hosts: Vec<(String, Option<HostKind>)>,
}

impl Ctx {
    /// A record time of this boot as wall ns, by the nearest PART or LINK before it.
    fn wall(&self, t: u64) -> Option<u64> {
        let (w, m) = self.base?;
        u64::try_from(i128::from(w) + i128::from(t) - i128::from(m)).ok()
    }

    /// True for a wall time before the entry's first PART: an earlier entry's, since a `continue`
    /// reads each session file again from its start (D57). No time is never before.
    fn before(&self, t: Option<u64>) -> bool {
        t.zip(self.first).is_some_and(|(t, first)| t < first)
    }

    /// `Some(kind)` when the `start` hosts list `host` (`*.x` matches by suffix).
    fn listed(&self, host: &str) -> Option<Option<HostKind>> {
        let h = host.to_ascii_lowercase();
        let hit = |p: &str| match p.strip_prefix('*') {
            Some(end) => end.starts_with('.') && h.ends_with(end),
            None => p == h,
        };
        self.hosts.iter().find(|(p, _)| hit(p)).map(|(_, k)| *k)
    }

    fn start(&mut self, ev: &Value) {
        let label = |k: &str| ev[k].as_str().and_then(hints::id);
        (self.connector, self.run) = (label("connector"), label("run"));
        self.segment = ev["segment"].as_u64().unwrap_or(0);
        // Printable ASCII, spaces kept: the first line of `<harness> --version` (at most 128
        // bytes), the build parsed from it and the version row applied (at most 64 each).
        let text = |k: &str, max: usize| {
            let ok = |v: &&str| v.len() <= max && v.bytes().all(|b| (b' '..=b'~').contains(&b));
            ev[k].as_str().filter(ok).map(str::to_string)
        };
        self.harness_version = text("harness_version", 128);
        self.harness_semver = text("harness_semver", 64);
        self.version_row = text("version_row", 64);
        let lists = ev
            .get("hosts")
            .and_then(Value::as_object)
            .into_iter()
            .flatten();
        self.hosts = lists
            .filter_map(|(_, l)| l.as_array())
            .flatten()
            .filter_map(|e| {
                let host = e.get("host")?.as_str()?.to_ascii_lowercase();
                Some((host, host_kind(e.get("kind").and_then(Value::as_str))))
            })
            .collect();
    }
}

/// The U1 sink. No `Debug`: it holds body bytes, which no panic or log may print (PRD-17 VR2).
#[derive(Default)]
pub struct Calls {
    ctx: Ctx,
    wire: wire::Wire,
    native: native::Native,
}

impl Calls {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes one record.
    pub fn push(&mut self, rec: &Record) {
        match rec {
            Record::Part {
                entry,
                boot,
                wall_ns,
                mono_ns,
                ..
            } => {
                if *boot != self.ctx.boot {
                    // The dead boot's open messages are cut by its gap (PRD-01 section 7).
                    self.wire.cut(&self.ctx);
                }
                (self.ctx.entry, self.ctx.boot) = (entry.clone(), *boot);
                self.ctx.base = Some((*wall_ns, *mono_ns));
                self.ctx.first.get_or_insert(*wall_ns);
            }
            Record::Link {
                wall_ns, mono_ns, ..
            } => self.ctx.base = Some((*wall_ns, *mono_ns)),
            Record::Event { json, .. } => {
                let ev = serde_json::from_slice::<Value>(json).unwrap_or(Value::Null);
                match ev.get("ev").and_then(Value::as_str) {
                    Some("start") => self.ctx.start(&ev),
                    Some("seal") => self.ctx.sealed = true,
                    _ => {}
                }
            }
            _ => {
                self.wire.push(&self.ctx, rec);
                self.native.push(&self.ctx, rec);
            }
        }
    }

    /// The table: wire rows in (boot, sid, msg) order, then native rows in (path, time) order,
    /// joined by reply id or by time (PRD-09 section 6).
    pub fn finish(mut self) -> CallTable {
        let c = &self.ctx;
        let base = CallTable {
            run: c.run.clone(),
            entry: c.entry.clone(),
            connector: c.connector.clone(),
            harness_version: c.harness_version.clone(),
            harness_semver: c.harness_semver.clone(),
            version_row: c.version_row.clone(),
            native_checked_on: hints::checked(c.connector.as_deref()).map(str::to_string),
            sealed: c.sealed,
            not_on_wire: self.wire.not_on_wire(),
            ..CallTable::default()
        };
        let tasks = std::mem::take(&mut self.wire.tasks);
        let (mut rows, replies) = self.wire.finish(&self.ctx);
        let ok = |r: &CallRow| r.kind == Kind::Call && r.outcome == Outcome::Ok;
        let c = self.ctx.connector.as_deref();
        let Some((per_thread, by_id)) = hints::join_of(c) else {
            for r in rows.iter_mut().filter(|r| r.kind == Kind::Call) {
                r.join = Some(Join::WireOnly);
            }
            return CallTable { rows, ..base };
        };
        let leg = self.native.finish(&self.ctx);
        // Calls the reader found, an earlier entry's included: a log holding only those was read.
        let read = !leg.rows.is_empty();
        let mut nat = leg.rows;
        nat.retain(|(r, _)| !self.ctx.before(r.wall_end));
        nat.sort_by(|a, b| (&a.0.path, a.0.wall_end).cmp(&(&b.0.path, b.0.wall_end)));
        let (mut pair, mut taken) = (vec![None; nat.len()], vec![false; rows.len()]);
        // By reply id: each native `requestId` takes the first unmatched ok wire call with it.
        let mut by_reply: HashMap<&str, Vec<usize>> = HashMap::new();
        for w in (0..rows.len()).rev().filter(|&w| by_id && ok(&rows[w])) {
            if let Some(id) = replies[w].as_deref() {
                by_reply.entry(id).or_default().push(w);
            }
        }
        for (n, (_, id)) in nat.iter().enumerate() {
            if let Some(w) = id.as_deref().and_then(|i| by_reply.get_mut(i)?.pop()) {
                (taken[w], pair[n]) = (true, Some(w));
            }
        }
        // Each native call, in time order, takes the earliest unmatched ok wire call that ends
        // 120 s before to 5 s after it; of its own thread where the wire names threads. A wire
        // call in that span whose usage equals the native call's goes first.
        let mut wires: Vec<usize> = (0..rows.len()).filter(|&w| ok(&rows[w])).collect();
        wires.sort_by_key(|&w| rows[w].wall_end);
        let mut order: Vec<usize> = (0..nat.len()).filter(|&n| pair[n].is_none()).collect();
        order.sort_by_key(|&n| nat[n].0.wall_end);
        let mut joined_by_time = 0;
        for n in order {
            let (nr, Some(t)) = (&nat[n].0, nat[n].0.wall_end) else {
                continue;
            };
            let lo = t.saturating_sub(120_000_000_000);
            let hi = t.saturating_add(5_000_000_000);
            let early = |&w: &usize| rows[w].wall_end.is_none_or(|e| e < lo);
            let near = |&&w: &&usize| rows[w].wall_end <= Some(hi);
            let free = |&&w: &&usize| {
                !taken[w] && (!per_thread || nr.thread.is_some() && rows[w].thread == nr.thread)
            };
            let from = wires.partition_point(early);
            let mut span = wires[from..].iter().take_while(near).filter(free);
            let first = span.clone().next();
            let same = |&&w: &&usize| same_usage(&rows[w].tokens, &nr.tokens);
            if let Some(&w) = span.find(same).or(first) {
                (taken[w], pair[n]) = (true, Some(w));
                joined_by_time += u64::from(by_id);
            }
        }
        for (nr, w) in nat.iter_mut().map(|x| &mut x.0).zip(pair) {
            let said = nr.tokens != Tokens::default();
            let Some(w) = w else {
                (nr.join, nr.usage_from) = (Some(Join::NativeOnly), said.then_some(Leg::Native));
                continue;
            };
            let r = &mut rows[w];
            r.thread = r.thread.take().or_else(|| nr.thread.clone());
            r.parent = r.parent.take().or_else(|| nr.parent.clone());
            if r.usage_from.is_none() && said {
                (r.tokens, r.extra) = (nr.tokens, nr.extra.clone());
                r.usage_from = Some(Leg::Native);
            }
            (r.join, nr.join) = (Some(Join::Matched), Some(Join::Matched));
        }
        for r in rows.iter_mut().filter(|r| r.kind == Kind::Call) {
            let lost = (per_thread && ok(r) && r.thread.is_none()).then_some(Join::Unattributed);
            r.join = r.join.or(lost).or(Some(Join::WireOnly));
        }
        // Zero native calls is not a readable leg when the wire had calls, or when native streams
        // were read (threads) or a model host was named not on the wire.
        let seen = rows.iter().any(ok) || !leg.threads.is_empty() || !base.not_on_wire.is_empty();
        // A connector with wire ids only has no native reader at all.
        let none = (!read && seen).then_some(Reason::NoNative);
        let reason = match leg.unreadable {
            _ if !hints::reads_native(c) => Some(Reason::NoReader),
            true => Some(Reason::SnapshotUnreadable),
            false => none,
        };
        let mut threads = leg.threads;
        let mut per: HashMap<&str, (u64, u64)> = HashMap::new();
        for x in &nat {
            if let Some(id) = x.0.thread.as_deref() {
                let e = per.entry(id).or_default();
                (e.0, e.1) = (e.0 + 1, e.1 + u64::from(x.0.join == Some(Join::NativeOnly)));
            }
        }
        for t in &mut threads {
            (t.native_calls, t.native_only) = per.get(t.id.as_str()).copied().unwrap_or_default();
        }
        let known: HashSet<String> = threads.iter().map(|t| t.id.clone()).collect();
        // A thread only the wire names takes the parent of its first row that names one, else the
        // one its thread database gives. A parent named with no rows of its own is no thread here
        // (its calls may sit in another entry): the children map still names it.
        let mut wire_only: BTreeMap<&String, Option<&String>> = BTreeMap::new();
        for r in &rows {
            if let Some(id) = r.thread.as_ref() {
                let p = wire_only.entry(id).or_default();
                *p = p.or(r.parent.as_ref());
            }
        }
        for (id, parent) in wire_only.into_iter().filter(|(id, _)| !known.contains(*id)) {
            threads.push(Thread {
                parent: parent.or_else(|| leg.parents.get(id)).cloned(),
                reason,
                ..Thread::new(id)
            });
        }
        rows.extend(nat.into_iter().map(|x| x.0));
        // A row of a child thread with no parent takes the one its thread entry gives. A thread
        // only the wire names is pushed with the table's reason and `native_calls` 0: read
        // `native_calls`, not `readable()`, for "this thread has native rows".
        let parents: HashMap<&str, &String> = threads
            .iter()
            .filter_map(|t| Some((t.id.as_str(), t.parent.as_ref()?)))
            .collect();
        for r in rows.iter_mut().filter(|r| r.parent.is_none()) {
            let p = r.thread.as_deref().and_then(|t| parents.get(t));
            r.parent = p.map(|p| (*p).clone());
        }
        let (db_set, native_until, harness_exited) =
            (leg.set).map_or((None, None, None), |u| (Some(u.id), u.until, u.exited));
        let children = leg.children.or_else(|| wire_kids(&threads, tasks));
        CallTable {
            rows,
            threads,
            children,
            task_logs: leg.task_logs,
            reason,
            native_form: reason.map_or(
                if leg.totals {
                    NativeForm::Totals
                } else {
                    NativeForm::PerCall
                },
                |_| NativeForm::None,
            ),
            db_set,
            native_until,
            harness_exited,
            joined_by_time,
            repeats_skipped: leg.repeats_skipped,
            copied_skipped: leg.copied_skipped,
            lines_unread: leg.lines_unread,
            ..base
        }
    }
}

/// The native usage `n` is said and agrees with the wire's `w`: the same whole input and output,
/// a count not said read as 0.
fn same_usage(w: &Tokens, n: &Tokens) -> bool {
    let key = |t: &Tokens| {
        let c = |x: Option<u64>| x.unwrap_or(0);
        let input = c(t.input).saturating_add(c(t.cached));
        (input.saturating_add(c(t.cache_write)), c(t.output))
    };
    *n != Tokens::default() && key(w) == key(n)
}

/// Parent thread id to its child ids, from the threads that name a parent and the `Task` calls a
/// thread socket's turns made (a child with no call of its own is still expected); `None` when
/// none does.
fn wire_kids(
    threads: &[Thread],
    tasks: BTreeMap<String, String>,
) -> Option<BTreeMap<String, Vec<String>>> {
    let mut kids: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let named = threads
        .iter()
        .filter_map(|t| Some((t.id.clone(), t.parent.clone()?)));
    for (id, p) in named.chain(tasks) {
        let v = kids.entry(p).or_default();
        if !v.contains(&id) {
            v.push(id);
        }
    }
    (!kids.is_empty()).then_some(kids)
}

#[derive(Parser)]
struct Args {
    path: PathBuf,
    #[arg(long)]
    json: bool,
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Runs `goalcup-verify usage <path> [--json] [--out <dir>]` (PRD-09 section 7): an entry, a run
/// folder or a part file; `--out` writes `<entry>.json` and `<entry>.calls.jsonl`. An entry that
/// cannot be read gets a line naming its folder, never record text, and the rest go on; exit 3
/// only when no entry gave output, else 0. A decode error partway through an entry still gives a
/// summary, with `read_error` true and a line on stderr, since what came before it is real.
pub fn run(args: Vec<OsString>) -> ExitCode {
    let a = match Args::try_parse_from(std::iter::once("usage".into()).chain(args)) {
        Ok(a) => a,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(if e.use_stderr() { 3 } else { 0 });
        }
    };
    let entries = match crate::input::resolve(&a.path, false, false) {
        Ok(i) => i.entries,
        Err(e) => {
            eprintln!("goalcup-verify: usage: {e}");
            return ExitCode::from(3);
        }
    };
    let mut done = 0;
    for e in &entries {
        match read_one(&a, e) {
            Ok(()) => done += 1,
            Err(x) => eprintln!("goalcup-verify: usage: {x}"),
        }
    }
    ExitCode::from(if done == 0 { 3 } else { 0 })
}

fn read_one(a: &Args, e: &crate::input::Entry) -> Result<(), String> {
    let dir = e.dir.display();
    let mut rd = crate::input::open(e).map_err(|x| format!("{dir}: {x}"))?;
    let (mut calls, mut n, mut broke) = (Calls::new(), 0, false);
    // An `Err` is a decode failure, and the read stops there.
    for it in rd.by_ref() {
        let Ok(it) = it else {
            broke = true;
            break;
        };
        calls.push(&it.rec);
        n += 1;
    }
    // A torn tail in an open frame is what a crash leaves; in a closed frame it is damage, and
    // the records after it are lost (`check`'s `torn_tail`).
    let tail = rd.tail();
    broke |= tail.truncated.is_some() && !tail.open_frame;
    if n == 0 {
        return Err(format!("no record could be read in {dir}"));
    }
    if broke {
        eprintln!("goalcup-verify: usage: the read stopped early in {dir}; the counts are partial");
    }
    let t = calls.finish();
    // The entry names the files, so only a plain id does; else the folder's name.
    let plain = !t.entry.is_empty() && t.entry.bytes().all(|b| b.is_ascii_alphanumeric());
    let name = if plain {
        t.entry.clone()
    } else {
        (e.dir.file_name()).map_or_else(|| "entry".into(), |f| f.to_string_lossy().into_owned())
    };
    let mut sum = out::summary(&t);
    sum["read_error"] = broke.into();
    if a.json || a.out.is_none() {
        let _ = writeln!(std::io::stdout(), "{sum}");
    }
    if let Some(d) = &a.out {
        let put = |path: PathBuf, body: &str| {
            std::fs::write(&path, body).map_err(|x| format!("{}: {x}", path.display()))
        };
        std::fs::create_dir_all(d).map_err(|x| format!("{}: {x}", d.display()))?;
        put(d.join(format!("{name}.json")), &format!("{sum}\n"))?;
        put(d.join(format!("{name}.calls.jsonl")), &out::calls_jsonl(&t))?;
    }
    Ok(())
}
