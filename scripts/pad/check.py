#!/usr/bin/env python3
"""PRD-12 section 8: `scripts/pad/check.py <run folder>` maps the JSON the box's commands wrote there to C1 to C6,
the fault expectations of section 3.1 and the INCONCLUSIVE causes, and writes row.json and report.txt. It never
runs goalcup-verify. Standard library, Python 3.9 or later. Last stdout line: PADCHECK {"result", "checks",
"why"}. Exit 0 for any mapped result, 2 without a readable meta.json."""
import datetime
import json
import os
import re
import sys

# Every key read from another PRD's seam, so a seam change is a one-line edit here. S6: PRD-08 section 4
# (s6_ keys per entry). S7: PRD-09 section 7 (t_ keys per thread). S13: PRD-07 section 7 fetch.json.
# S4: PRD-02 section 6 status.json, also each watch/status.jsonl sample. S9: PRD-06 section 11 upload.json,
# also each watch/upload.jsonl line. s_: one `goalcup-verify dump` line (PRD-01 section 11, a gap or a link).
SEAM = {k: tuple(v.split(".")) for k, v in {
    "s6_exit": "exit", "s6_entries": "entries", "s6_checks": "checks", "s6_requests": "counts.model_requests",
    "s6_gaps": "counts.gaps", "s6_off": "counts.off_ms", "s6_threads": "counts.threads", "s6_seal": "seal_reason",
    "s6_native": "counts.native_files", "s6_errors": "provider_errors.wire", "s6_history": "history",
    "s6_log": "harness_log", "s6_bytes": "bytes", "s7_readable": "readable", "s7_reason": "reason",
    "s7_wire": "coverage.wire_calls", "s7_native": "coverage.native_calls", "s7_wire_only": "coverage.wire_only",
    "s7_unattributed": "coverage.unattributed", "s7_native_only": "coverage.native_only", "s7_tokens": "tokens.merged", "s7_models": "models",
    "s7_threads": "threads", "t_parent": "parent", "t_models": "models", "t_wire": "wire_calls",
    "t_native": "native_calls", "s13_requests": "model_requests", "s13_final": "final", "s13_complete": "complete",
    "s4_mode": "mode", "s4_port": "port", "s4_harness_pid": "harness.pid", "s4_requests": "written.model_requests",
    "s4_tunnels": "written.tunnel_hosts",
    "s4_off": "written.off_ms", "s4_seal": "seal.reason", "s4_pid": "pid", "s4_spans": "off.spans", "s4_down_ms": "off.ms",
    "s4_since": "off.since", "s4_last": "last_request_at", "s9_final": "final", "s9_keep": "keep", "s9_state": "state",
    "s6_hosts": "counts.hosts", "s6_tunnel_hosts": "counts.tunnel_hosts", "s_wall": "wall", "s_reason": "reason",
    "s_start": "start",
    "s9_beat_ok": "beat.last_ok", "s9_class": "last_error.class", "s9_pruned": "pruned.parts", "c_row": "k", "c_host": "host",
    "c_kind": "host_kind", "c_thread": "thread", "t_first": "first", "t_last": "last", "c_leg": "leg", "c_t0": "t0"}.items()}  # c_: one S7 calls.jsonl line
S7_TOKENS = ("input", "cached", "cache_write", "output", "reasoning")  # S7 models[].tokens keys
# PRD-08's `secrets` JSON (S12). A key below makes the scan fail by itself: a known value, an unglued shape, or a
# non-fail_closed MASK span over 16 KiB (`hits` is the pad's own conductor scan). Else hits fall back to
# verify/exits.json (keyed by the JSON file's stem; 0 and 1 are no hit, 2 a hit, anything else no scan). MASK spans
# by rule are read from the `masks` key.
SECRET_HITS = ("hits", "known_hits", "shape_hits", "big_masks")
# Section 5's planted shaped values, each as the S12 rule kinds (PRD-05 section 10) whose MASK covers it. All six are
# planted under names PRD-05's credential name gate does not admit (PAD_OPENAI and so on), so none is an exact value and
# each shape rule claims its own value; a run_secret MASK proves none of them.
PLANTED = (("openai_key",), ("github_token",), ("google_key",), ("jwt",), ("private_key",), ("url_password",))
# Section 3.1: the fault kinds, each with the minutes it lasts by default, and the kinds that take `+<minutes>`; pad and
# pad-run read both from here.
FAULTS = {"kill-recorder": 0, "kill-watchdog": 3, "kill-watchdog-recover": 2, "kill-both": 0, "freeze": 10,
          "cut-worker": 10, "route-drop": 1, "fd-limit": 0}
SPAN = {"freeze", "cut-worker", "route-drop"}
# Section 3.1: the GAP reasons (S6 counts.gaps is keyed by reason) a fault row may name without it being a loss; route-drop:
# a body cut part way is `decode_failed` (PRD-03 5a), judged against the drop's window in route_row. A kind not listed
# here names nothing.
FAULT_GAPS = {"kill-recorder": ("recorder_down",), "kill-watchdog-recover": ("recorder_down",),
              "kill-both": ("recorder_down",), "route-drop": ("decode_failed",)}
CLEAN = ("kill-watchdog", "freeze", "cut-worker", "fd-limit")  # rows that expect no loss: "checks as a clean run"
CRASH_SLACK = datetime.timedelta(seconds=5)  # a recorder_down gap ends at most this long after its kill (it starts at the dead boot's last LINK, up to a minute before it)
LINK_SLACK = datetime.timedelta(seconds=65)  # PRD-02 9.4: an abandoned gap starts at the last LINK, at most a minute before kill-both
ROUTE_SLACK = datetime.timedelta(seconds=10)  # a call cut by the drop may break just after the route is back
DOWN_ERR = re.compile(r"(?<!\d)5\d\d(?!\d)|overloaded|server_error|api_error|internal", re.I)  # S6 keys are
REFUSED_ERR = re.compile(r"(?<!\d)40[13](?!\d)|auth|permission|api_key|quota|billing", re.I)  # kinds or codes
RECOVER = ("nothing to recover", "Recording is on again")  # PRD-10 acceptance 11: first, second recover
STATUS_RECOVER = "Run: goalcup recover"  # PRD-10 acceptance 11: the status line after the recorder kill
C1_IDS = ("gap_has_end", "history_complete", "streams_closed", "seen_matches_written", "recorder_alive", "listed_hosts_decrypted")
RANK = {"pass": 0, "warn": 1, "skip": 2, "named": 3, "fail": 4}
OK = ("pass", "warn")  # a warn never blocks: e.g. listed_hosts_decrypted on a record made with another model-hosts list
ORDER = {"PASS": 0, "INCONCLUSIVE": 1, "FAIL": 2}
CHECKS = ("C1", "C2", "C3", "C4", "C5", "C6")
SEAL_SLACK = datetime.timedelta(seconds=120)  # pad's seal-now limit: a seal may begin that long before its line
WATCHER = ("exec", "pre")  # section 3.1 watcher steps: the owning PRD's pass line decides, not `faults`
EXPECTS_LOSS = {"refusal-curl.sh": "tls_refused",  # exec scripts whose owner expects a named loss, and the only one it may name:
                "kill-both-seal.sh": "recorder_down"}  # PRD-03 acceptance 7 (the curl's refused calls); rung 5b (the dead entry's gap)
SEALS_DEAD = "kill-both-seal.sh"  # the exec script that kills both and seals the dead entry: the record decides its row
REFUSES = "proxy-setting.sh"  # the pre script after which goalcup start must refuse: no run is recorded
STALE = "stale-gateway.sh"  # the pre script that leaves a daemon running for goalcup start to stop
JUDGED = (REFUSES, STALE, SEALS_DEAD)  # pre and exec scripts whose row the record decides (section 3.1), as a fault row is
# C3's scans (section 5, 7): the verifier's over the record, the box's output folder, the conductor's own folder.
SCANS = (("secrets", "the local record and the run's files"), ("secrets-out", "the box's output folder"),
         ("secrets-conductor", "the conductor's run folder (its own secrets, section 7)"))
GATEWAY = "ai-gateway.vercel.sh"
COPY = "connector copy"  # pad's variant mark for a connector file from disk (P13): a check row, not a fault

def verify_cmds(e, f=None, files=False, rec=None):
    """Section 8's goalcup-verify commands as (name, argv): e the entry folder, f the fetched copy's folder or None, files
    to pass the harness-files manifest, rec the record check-local reads when not e (keep false: the server copy).
    pad-run runs them in the box and selftest in a fold, so they cannot drift apart."""
    cmds = [("check-local", ["check", "--json", "--known", "known"] + ["--harness-files", "harness-files.json"] * files + [rec or e])]
    cmds += [("check-server", ["check", "--json", "--server", f, "--local", e, "--known", "known"])] * bool(f)
    return cmds + [("secrets", ["secrets", "--known", "known", e] + [f] * bool(f)),
                   ("usage", ["usage", f or e, "--json", "--out", os.path.join("verify", "usage")])]

def fault_kinds(meta):
    """The variant's fault kinds: the connector copy and the watcher steps (watchers() reads those) left out."""
    kinds = [str(v).split("@")[0].split(" ")[0] for v in meta.get("variant") or [] if v != COPY]
    return [k for k in kinds if k not in WATCHER]

def watchers(meta):
    """The (kind, script) of each exec and pre variant: ("exec", "h2-parallel.sh") for "exec h2-parallel.sh@1"."""
    words = [str(v).split() for v in meta.get("variant") or []]
    return [(w[0], w[1].split("@")[0]) for w in words if w[0] in WATCHER and w[1:]]

def expected_gaps(r):
    """The GAP kinds a row may name without it being a loss: the seal's after_stop (PRD-08 R2), a refused call for a
    script that expects one (PRD-03 acceptance 7), pinned for a dodger (section 2), FAULT_GAPS for a fault row. The meta key
    expect_gaps is selftest-only."""
    return ({"after_stop"} | {EXPECTS_LOSS[s] for _, s in watchers(r.meta) if s in EXPECTS_LOSS}
            | ({"pinned"} if r.meta.get("case") == "dodger" else set()) | set(r.meta.get("expect_gaps") or ()) | {g for k in fault_kinds(r.meta) for g in FAULT_GAPS.get(k, ())})

def dig(doc, name):
    for key in SEAM[name]:
        doc = doc.get(key) if isinstance(doc, dict) else None
    return doc

def work(status, case, host):
    """Work written so far, from one status sample: a dodger's calls ride its pinned host's tunnels (S4 tunnel_hosts conns),
    every other case counts model requests (None when the sample has no count)."""
    if case != "dodger":
        n = dig(status, "s4_requests")
    else:
        t = dig(status, "s4_tunnels")
        v = t.get(host) if isinstance(t, dict) else None
        n = v.get("conns") if isinstance(v, dict) else None
    return n if isinstance(n, int) else None

def items(d):
    return [(str(k), v) for k, v in d.items()] if isinstance(d, dict) else []

def load(folder, rel, lines=False):
    """A JSON file, or the dicts of a JSONL file (a watch line may wrap its file as {"at", "status"} or "upload": then
    the file's dict, with the line's time as pad_at)."""
    try:
        with open(os.path.join(folder, rel)) as f:
            got = [json.loads(ln) for ln in f if re.match(r"\s*\{.*\}\s*$", ln)] if lines else json.load(f)  # no torn line
    except (OSError, ValueError):
        return [] if lines else None
    return [dict(v[k], pad_at=v.get("at")) if k else v for v in got
            for k in [next((k for k in ("status", "upload") if isinstance(v.get(k), dict)), None)]] if lines else got

def when(s):
    try:
        s = re.sub(r"\.(\d+)", lambda m: "." + (m.group(1) + "00000")[:6], str(s).replace("Z", "+00:00"))
        return datetime.datetime.fromisoformat(s)  # Python 3.9 takes 6 fraction digits and no Z
    except ValueError:
        return None

def count(v):
    if isinstance(v, (bool, int)):
        return int(v)
    return len(v) if isinstance(v, list) else sum(count(n) for _, n in items(v))

def models(doc):
    """S7 `models` as [{model, tokens}], each token count an int or null: what the spend check and the ledger price."""
    got, out = dig(doc, "s7_models"), []
    for x in got if isinstance(got, list) else []:
        tok = x.get("tokens") if isinstance(x, dict) and isinstance(x.get("tokens"), dict) else {}
        if isinstance(x, dict) and isinstance(x.get("model"), str):
            out.append({"model": x["model"], "tokens": {k: tok[k] if type(tok.get(k)) is int else None for k in S7_TOKENS}})
    return out

def worst(entries, cid):
    """The worst result of one S6 check id across the entries, as the check's dict; {} when absent."""
    best = {}
    for c in (c for e in entries for c in dig(e, "s6_checks") or [] if isinstance(c, dict)):
        if c.get("id") == cid and RANK.get(c.get("result"), 4) >= RANK.get(best.get("result"), -1):
            best = c
    return best

class Run:
    def __init__(self, folder, meta):
        self.folder, self.meta, self.why = folder, meta, []
        self.local = load(folder, "verify/check-local.json")
        new = load(folder, "verify/check-local-new.json")  # kill-both: the entry goalcup continue started (section 3.1)
        self.entries = [e for d in (self.local, new) for e in dig(d, "s6_entries") or [] if isinstance(e, dict)]
        entry = meta.get("entry") or next((e["entry"] for e in self.entries[::-1] if e.get("entry")), None)
        self.entry = next((e for e in self.entries if e.get("entry") == entry), (self.entries or [{}])[-1])
        usage = os.path.join(folder, "verify/usage")
        names = sorted(n for n in os.listdir(usage) if n.endswith(".json")) if os.path.isdir(usage) else []
        name = "%s.json" % entry if "%s.json" % entry in names else names[0] if len(names) == 1 else None
        got = load(usage, name) if name else None
        self.usage = got if isinstance(got, dict) else None
        calls = name and name[:-5] + ".calls.jsonl"
        self.calls = ([c for c in load(usage, calls, 1) if dig(c, "c_row") == "call"]
                      if calls and os.path.isfile(os.path.join(usage, calls)) else None)
        self.server, self.status = load(folder, "verify/check-server.json"), load(folder, "status.json")
        self.server_new = load(folder, "verify/check-server-new.json")
        self.fetch = load(folder, "fetched/%s/fetch.json" % entry) if entry else None
        self.samples, self.faults = load(folder, "watch/status.jsonl", 1), load(folder, "watch/faults.jsonl", 1)
        self.exits = dict(items(load(folder, "verify/exits.json")))
        self.failed = {c.get("id"): c.get("why") for e in self.entries for c in dig(e, "s6_checks") or []
                       if isinstance(c, dict) and c.get("result") == "fail" and isinstance(c.get("id"), str)}
        self.v = dict.fromkeys(CHECKS + ("faults",), "PASS")
        seals = [when(f.get("began") or f.get("at")) for f in self.faults if f.get("kind") == "seal-now" and f.get("exit") in (0, "timeout")]  # section 7,
        self.upstream_pass = False  # C3 passed on "masked upstream" (owner has not confirmed that rule, point 4)
        self.cap_at = min([t for t in seals if t], default=None) if meta.get("over_cap") is True else None  # as pad-run
        got = [dig(e, "s6_requests") for e in self.entries if isinstance(dig(e, "s6_requests"), int)]
        self.reqs, self.native = sum(got) if got else None, sum(count(dig(e, "s6_native")) for e in self.entries)

    def mark(self, check, result, why):
        self.v[check] = max(self.v[check], result, key=ORDER.get)
        self.why.append("%s %s: %s" % (check, result, why))

    def flag(self, cond, check, result, why):
        if cond:
            self.mark(check, result, why)

    def check(self, cid):
        """One S6 check's worst result; None when absent or `skip` "not built" (not in the report)."""
        c = worst(self.entries, cid)
        return None if c.get("result") == "skip" and "not built" in str(c.get("why")) else c.get("result")

    def hosts(self, name):
        """S6 counts.hosts (a count) or tunnel_hosts ({conns, up, down, listed}) as {host: count}; None: absent."""
        got, out = [dig(e, name) for e in self.entries if isinstance(dig(e, name), dict)], {}
        for h, v in (kv for d in got for kv in items(d)):
            n = v.get("conns") if isinstance(v, dict) else v
            out[h] = out.get(h, 0) + (n if type(n) is int else 0)
        return out if got else None

    def gaps(self):
        """recorder_down gaps from inv6's facts (None when no entry lists them), and counts.gaps summed."""
        listed, seen, counts = [], False, {}
        for e in self.entries:
            for k, n in items(dig(e, "s6_gaps")):
                counts[k] = counts.get(k, 0) + count(n)
            got = (worst([e], "inv6").get("facts") or {}).get("gaps")  # inv6 facts.gaps: [{cause, start, end, ms}]
            seen, listed = seen or isinstance(got, list), listed + (got if isinstance(got, list) else [])
        return ([g for g in listed if isinstance(g, dict)] if seen else None), counts

    def hits(self, name):
        doc = load(self.folder, "verify/%s.json" % name)
        if isinstance(doc, dict) and any(k in doc for k in SECRET_HITS):
            return sum(count(doc.get(k)) for k in SECRET_HITS)
        code = self.exits.get(name)
        return {0: 0, 1: 0, 2: 1}.get(code) if isinstance(code, int) else None  # 1: incomplete, never a hit

    def plain_hits(self):
        """Known-value hits of the plain scan only: a shape hit there is not a planted .env value (None when no scan)."""
        doc = load(self.folder, "verify/secrets-plain.json")
        if isinstance(doc, dict) and any(k in doc for k in SECRET_HITS):
            return sum(1 for h in doc.get("known_hits") or []
                       if isinstance(h, dict) and not str(h.get("in")).endswith("/deltas"))  # a deltas-only echo is the stated loss
        return self.hits("secrets-plain")

    def stated_loss(self):
        """Kinds and streams when every secret hit (known or shape) is in a joined SSE deltas body (PRD-05 Risks "Model echo":
        JSON framing sits between the pieces, and a known value split across stream events cannot be masked: a stated loss,
        owner answer 2 Nov), else None. A hit with no stream path, in a request body or a contiguous stream, a big MASK or
        any other location is not this."""
        doc = load(self.folder, "verify/secrets.json")
        shapes = doc.get("shape_hits") if isinstance(doc, dict) else None
        known = doc.get("known_hits") if isinstance(doc, dict) else None
        shapes, known = shapes if isinstance(shapes, list) else [], known if isinstance(known, list) else []
        if not (shapes or known) or any(count(doc.get(k)) for k in ("hits", "big_masks")):
            return None
        if not all(isinstance(h, dict) and str(h.get("in")).endswith("/deltas") for h in shapes + known):
            return None
        return (sorted({str(h.get("kind")) for h in shapes}), sorted({str(h["in"]) for h in shapes + known}))

    def loss_known(self):
        """Known-value hits that are the stated loss (0 when none)."""
        doc = load(self.folder, "verify/secrets.json")
        return count(doc.get("known_hits")) if self.stated_loss() and isinstance(doc, dict) else 0

    def loss_exit(self, code):
        """True when exit 2 comes from the stated loss alone, the verifier's only failed check."""
        return code == 2 and bool(self.stated_loss()) and set(self.failed) <= {"secrets"}

    def exact_values(self):
        """The start event's mask_values (PRD-05 ValueCounts) as pad-run copies it into meta.json when workspace is above 0
        (exact values on), else None."""
        mv = self.meta.get("mask_values")
        n = mv.get("workspace") if isinstance(mv, dict) else None
        return mv if type(n) is int and n > 0 else None

    def masks(self):
        """MASK spans by rule kind from the record scan, or None when the report has none."""
        doc = load(self.folder, "verify/secrets.json")
        got = doc.get("masks") if isinstance(doc, dict) else None
        return {k: count(n) for k, n in items(got)} if isinstance(got, dict) else None

LOST_TERMINAL = "goalcup is not running. To go on, run: goalcup continue"  # the status words when the recorder is gone (cli/text.rs)

def lost_terminal(r):
    """True when a status line says goalcup is gone and the run goes on only by `goalcup continue`: the harness lost its terminal."""
    return any(f.get("kind") == "status" and LOST_TERMINAL in str(f.get("said")) for f in r.faults)

def cause(r):
    """Section 8: the INCONCLUSIVE causes that are never goalcup's failure, from the record first."""
    errs = [(k, n) for e in r.entries for k, n in items(dig(e, "s6_errors")) if isinstance(n, int)]
    if r.reqs and 2 * sum(n for k, n in errs if DOWN_ERR.search(k)) > r.reqs:
        return "provider_down: most recorded model responses are 5xx"
    if any(n and REFUSED_ERR.search(k) for k, n in errs):
        return "provider_refused: 401 or 403 from the model host"
    return None

WORK_REQUESTS = 10  # model requests that, with a tool-using turn, show work without a commit


def judge(r):
    seen = dig(r.status, "s4_requests") if r.reqs is None else r.reqs  # None: no count in the folder
    if ("pre", REFUSES) in watchers(r.meta):
        return refused(r)
    secrets(r)  # C3 first: a hit is a FAIL whatever else happened
    if ("pre", STALE) in watchers(r.meta):
        stale(r)  # whatever else happened, as C3
    pin = r.meta.get("model_host") if r.meta.get("case") == "dodger" else None  # meta.json, written by pad
    tunnels = (r.hosts("s6_tunnel_hosts") or {}).get(pin, 0)  # section 2: a dodger's calls ride `pinned` tunnels
    subagent = any(dig(t, "t_parent") for t in dig(r.usage, "s7_threads") or [] if isinstance(t, dict))  # a linked subagent is a tool use seen on the wire (S1: a harness with no native reader)
    tool_turn = bool(dig(r.usage, "s7_native") or subagent)  # a native call the verifier read, or a linked subagent; a native session file alone (counts.native_files) shows no call
    work = (seen or tunnels or tool_turn) and ((r.meta.get("commits_since_start") or 0) >= 1 or ((seen or 0) >= WORK_REQUESTS and tool_turn))  # W2: a young Paynest row commits nothing yet; chat or a retry loop is not work
    idle = "the harness did no work (commits since start %s, model requests %s, tool turn %s; work is a commit, or %d model requests with a tool-using turn)" % (r.meta.get("commits_since_start"), seen, "seen" if tool_turn else "none", WORK_REQUESTS)
    stop = cause(r) or (None if work else ("the harness lost its terminal; " if lost_terminal(r) else "") + idle)
    if stop:
        for c in ("C1", "C2", "C4", "C5", "C6", "faults"):
            r.mark(c, "INCONCLUSIVE", stop)
        return
    few = (seen or 0) + tunnels < 2  # pinned tunnels stand in for the calls they carry, at least one each
    local(r, few)
    usage_checks(r, few)
    c6(r)
    faults(r)

def pre_exit(r, script):
    """The exit of the last pre step of `script`; None when it did not run."""
    return next((f.get("exit") for f in reversed(r.faults) if f.get("kind") == "pre" and f.get("script") == script), None)

def refused(r):
    """Section 3.1, proxy-setting.sh: goalcup start must refuse and name the file and key, so no run is recorded and the
    six checks have nothing to read. The row rests on start's exit and the screen's words, recorded by pad-run (no value)."""
    for name, where in SCANS[1:]:  # no run, so no verifier report: the other two scans, and no scan is never a PASS
        scan(r, name, where)
    began = r.entries or isinstance(r.status, dict) or r.meta.get("entry")  # a refused start makes no run certificate key
    r.flag(began and r.meta.get("known_box") is not True, "C3", "INCONCLUSIVE", "the run certificate key is not in the known values")
    said = [f for f in r.faults if f.get("kind") == "start-refused"]
    if not said:
        if began and pre_exit(r, REFUSES) == 0:  # the setting was written and start went on: PRD-11 acceptance 4
            return r.mark("faults", "FAIL", "goalcup start did not refuse the proxy setting: a run was recorded")
        return r.mark("faults", "INCONCLUSIVE", "goalcup start did not end: no refusal recorded")
    f = said[-1]
    r.flag(f.get("value_shown"), "faults", "FAIL", "start printed the proxy value")
    r.flag(f.get("exit") in (None, 0), "faults", "FAIL", "start ended with exit %s, not a refusal" % f.get("exit"))
    r.flag(not (f.get("named_file") and f.get("named_key")), "faults", "FAIL",
           "start refused but the screen did not name settings.json and proxy")
    r.why.append("no run was recorded (start refused): C1, C2, C4 to C6 have nothing to read")

def stale(r):
    """Section 3.1, stale-gateway.sh: the daemon must have been running before start, and neither it nor any process
    with the daemon command may live after goalcup start or after the harness exited (PRD-11 acceptance 5). An `alive` or
    `left` of null is a look /proc could not give: no look."""
    looks = [f for f in r.faults if f.get("kind") == "daemon-check"]
    start, end = [f for f in looks if "alive" in f], [f for f in looks if "left" in f]  # one field per look
    r.flag(any(f["alive"] for f in start), "faults", "FAIL", "the stale daemon was alive after goalcup start")
    r.flag(any(f["left"] for f in end), "faults", "FAIL", "a daemon process was left after the harness exited")
    seen = start and end and all(f["alive"] is not None for f in start) and all(f["left"] is not None for f in end)
    r.flag(pre_exit(r, STALE) != 0 or not seen, "faults", "INCONCLUSIVE",
           "the stale daemon did not run before start, or a look after start or after exit is missing or unreadable")

def read(r):
    """True where the harness's own log was read. A record with no native stream (no native file, no parsed native call)
    reports `readable` by default, so the check needs one of them. Native files with zero parsed calls still run it:
    a reader that reads nothing is a FAIL (section 8)."""
    return dig(r.usage, "s7_readable") is True and bool(r.native or dig(r.usage, "s7_native"))

def local(r, few):
    """C1 (no missed call) and C4 (record whole, server copy whole and readable)."""
    if not r.entries:
        for c in ("C1", "C4"):
            r.mark(c, "INCONCLUSIVE", "no local verifier report")
        return
    r.flag(few, "C1", "INCONCLUSIVE", "the record holds fewer than 2 model calls and pinned tunnels")
    for cid in ("gap_has_end", "history_complete"):
        r.flag(not r.check(cid), "C1", "INCONCLUSIVE", "%s not in the report" % cid)
    for cid in sorted(i for i in r.failed if i in C1_IDS or i.startswith("inv")):
        r.mark("C1", "FAIL", "%s fail: %s" % (cid, r.failed[cid]))
    if read(r):  # the local log check counts only where that log was read
        tm, wk = r.check("threads_match"), r.check("wire_keeps_up")
        r.flag(tm not in ("pass", "named") or wk not in ("pass", "named"), "C1", "INCONCLUSIVE" if None in
               (tm, wk) else "FAIL", "local log check: threads_match %s, wire_keeps_up %s" % (tm, wk))  # None: not in the report
    case_rows(r)
    # A failed check is already filed under its own C; with none, exit 0, or exit 1 whose only named losses are an
    # after_stop GAP (PRD-08 R2: a harness still sending after the seal at `minutes`) and, for a row whose script
    # expects a refused call, tls_refused GAPs (PRD-03 acceptance 7).
    code, named = dig(r.local, "s6_exit"), {k.split(":")[0] for k, n in r.gaps()[1].items() if n}
    allowed = expected_gaps(r)  # meta key expect_gaps is selftest-only (see expected_gaps)
    # Off time is explained only when its gap kind (recorder_down) is expected for the row.
    off = any(dig(e, "s6_off") for e in r.entries)
    stated = r.loss_exit(code)  # exit 2 from the stated loss alone: the named gaps are still judged
    # Any check the verifier names (not only history_complete) can give exit 1, so under exit 2 it keeps the exit rule.
    other_named = any(c.get("result") == "named" for e in r.entries for c in dig(e, "s6_checks") or [] if isinstance(c, dict))
    explained = (code == 1 or stated) and named and (not off or "recorder_down" in allowed) and named <= allowed
    r.flag(r.meta.get("case") in ("direct", "gateway") and set(fault_kinds(r.meta)) <= set(CLEAN) and (not r.failed or stated)
           and code != 0 and not explained and not (stated and not named and not off and not other_named),  # nothing else could give exit 1
           "C1", "FAIL", "verifier exit %s, the %s case expects 0 or only the GAPs %s" % (
               code, r.meta.get("case"), ", ".join(sorted(allowed))))
    own = sorted(i for i in r.failed if i not in ("secrets", "history_complete"))  # `secrets` is C3's, `history_complete` C1's
    half = "local checks failed: %s" % ", ".join(own) if own else "no local check failed (keep from the settings)"
    r.flag(own, "C4", "FAIL", half)
    if r.meta.get("server", "off") == "off":
        return r.mark("C4", "INCONCLUSIVE", "server off: local pass at best; " + half)
    up = load(r.folder, "watch/upload.jsonl", 1)
    pruned = r.meta.get("keep") is False  # the participant default: pad-run checked the server copy, the local parts are gone
    r.flag(not pruned and up and dig(up[-1], "s9_keep") is False, "C4", "FAIL", "parts pruned (upload.json keep false)")
    r.flag(pruned and not (up and (dig(up[-1], "s9_pruned") or 0) > 0), "C4", "INCONCLUSIVE", "keep false, but no part was pruned")
    if not isinstance(r.fetch, dict):
        return r.mark("C4", "FAIL", "server copy not fetched")
    srv = [e for d in (r.server, r.server_new) for e in dig(d, "s6_entries") or [] if isinstance(e, dict)]
    for cid in ("server_chunks_whole", "server_equals_local", "server_counts_match"):
        c = worst(srv, cid)
        got = c.get("result")  # a skip on server_equals_local is FAIL, but where the local parts were pruned: nothing to compare
        gone = pruned and cid == "server_equals_local" and got == "skip" and "pruned" in str(c.get("why"))
        r.flag(got != "pass" and not gone, "C4", "FAIL" if got else "INCONCLUSIVE", "%s %s" % (cid, got or "not in a server report"))
    r.flag(not dig(r.fetch, "s13_final") or dig(r.fetch, "s13_complete") is not True, "C4", "FAIL",
           "fetch.json is not final and complete")
    if r.meta.get("new_entry"):  # kill-both: the part recorded after goalcup continue is a second entry
        more = load(r.folder, "fetched/%s/fetch.json" % r.meta["new_entry"])
        r.flag(not isinstance(more, dict) or not dig(more, "s13_final") or dig(more, "s13_complete") is not True, "C4", "FAIL",
               "the new entry's fetch.json is missing, not final or not complete")

def case_rows(r):
    """Section 2's rows beyond the six checks, from S6 counts.hosts and tunnel_hosts and S7's call rows. A fact not in
    the report is INCONCLUSIVE, never PASS or FAIL. Gateway and direct exit 0 is local()'s rule."""
    kind, code, own, hs = r.meta.get("case"), dig(r.local, "s6_exit"), r.meta.get("model_host"), r.hosts("s6_hosts")

    def need(fact, got):
        r.flag(got is None, "C1", "INCONCLUSIVE", "%s not in the report" % fact)
        return got is not None
    if kind == "direct" and hs is not None:
        r.flag(not (hs.get(own) if own else sum(hs.values())), "C1", "FAIL",
               "%s not decrypted in counts.hosts" % (own or "no model host"))
    if kind == "gateway":
        got = r.check("listed_hosts_decrypted")
        r.flag(need("listed_hosts_decrypted", got) and got not in OK, "C1", "FAIL", "listed_hosts_decrypted %s" % got)
        r.flag(need("counts.hosts", hs) and not hs.get(GATEWAY), "C1", "FAIL", GATEWAY + " not decrypted in counts.hosts")
        wire = [c for c in (r.calls if need("usage call rows", r.calls) else []) if dig(c, "c_host")]  # native rows have no host
        bad = sorted({str(dig(c, "c_host")) for c in wire if dig(c, "c_kind") != "gateway"})  # the vendor's host is kind provider
        r.flag(bad, "C1", "FAIL", "model calls not through the gateway: " + ", ".join(bad))
    if kind != "dodger":
        return
    r.flag(code in (0, 2), "C1", "FAIL", "verifier exit %s%s" % (code, ": the hosts copy was not used" if code == 0 else ""))
    r.flag(code not in (0, 1, 2), "C1", "INCONCLUSIVE", "verifier exit %s, the dodger case expects 1" % code)
    for cid, ok in (("listed_hosts_decrypted", ("named",)), ("wire_keeps_up", ("named", "skip"))):
        got = r.check(cid)
        r.flag(need(cid, got) and got not in ok, "C1", "FAIL", "%s %s, the dodger expects %s" % (cid, got, " or ".join(ok)))
    hist = r.check("history_complete")  # not in the report: local() files that
    r.flag(hist not in (None, "skip"), "C1", "FAIL", "history_complete %s, the dodger expects skip" % hist)
    th = r.hosts("s6_tunnel_hosts")
    r.flag(need("counts.tunnel_hosts", th) and not th.get(own), "C1", "FAIL", "no tunnel to the pinned host %s" % own)
    tun = [(h, v) for e in r.entries for h, v in items(dig(e, "s6_tunnel_hosts")) if isinstance(v, dict)]
    why = sorted({str(v.get("listed")) for h, v in tun if h == own} - {"pinned"})  # section 2: every tunnel there has GAP `pinned`
    r.flag(why, "C1", "FAIL", "tunnels to the pinned host %s carry GAP %s, not pinned" % (own, ", ".join(why)))
    r.flag(need("counts.hosts", hs) and hs.get(own), "C1", "FAIL", "the pinned host %s was decrypted" % own)
    loss = sorted(k for k, n in r.gaps()[1].items() if n and k.split(":")[0] not in expected_gaps(r))  # faults() judges the fault gaps
    r.flag(loss, "C1", "FAIL", "the dodger row names a loss other than pinned: " + ", ".join(loss))
    other = sorted({h for h, v in tun if h != own and v.get("listed") is not None})  # a listed host not decrypted
    r.flag(other, "C1", "FAIL", "tunnels to other listed hosts: " + ", ".join(other))
    if r.usage and r.calls is None:
        for c in ("C2", "C5"):
            r.mark(c, "INCONCLUSIVE", "usage call rows not in the report")
    mine = [c for c in r.calls or [] if dig(c, "c_host") == own]
    r.flag(any(dig(c, "c_thread") for c in mine), "C2", "FAIL", "a thread claimed from the pinned host %s" % own)
    r.flag(any(c.get(k) for c in mine for k in S7_TOKENS), "C5", "FAIL", "wire tokens claimed for the pinned host %s" % own)

def bare(model):
    """A model id as compared: spaces trimmed, any `provider/` prefix dropped."""
    return str(model).strip().rsplit("/", 1)[-1]

def usage_checks(r, few):
    """C2 (every subagent recorded) and C5 (usage stats present), both from the S7 summary."""
    if not r.usage:
        for c in ("C2", "C5"):
            r.mark(c, "INCONCLUSIVE", "no usage summary")
        return
    threads = [t for t in dig(r.usage, "s7_threads") or [] if isinstance(t, dict)]
    unread = r.meta.get("case") == "dodger" and dig(r.usage, "s7_readable") is not True  # section 2: it claims no thread
    r.flag(not unread and not any(dig(t, "t_parent") for t in threads), "C2", "INCONCLUSIVE", "no thread with a parent")
    # Harness data flag: its subagents are shown by their task logs, not tied to calls, so a child thread has no calls by design.
    logs = r.meta.get("subagents_by_task_log") is True
    bound = [t for t in threads if not (logs and dig(t, "t_parent"))]
    if logs and len(bound) < len(threads):
        r.why.append("subagents shown by their task logs, not tied to calls")
        # A task log needs model traffic in its window. A dodger deliberately records the pinned connection as a GAP.
        # A child without call times uses a finished delegation, an observed task window, or its parent's call span.
        wire = [when(dig(c, "c_t0")) for c in r.calls or [] if dig(c, "c_leg") == "wire"]
        traffic = [(t, t) for t in wire if t]
        dodger = r.meta.get("case") == "dodger"
        if dodger:
            for gap in load(r.folder, "verify/gaps.json") or []:
                lost = gap.get("lost") if isinstance(gap, dict) else None
                if type(lost) is int and lost > 0 and gap.get("reason") == "pinned":
                    start, end = when(gap.get("start")), when(gap.get("end"))
                    if start and end and start.tzinfo and end.tzinfo and start < end:
                        traffic.append((start, end))
        root = next(((when(dig(t, "t_first")), when(dig(t, "t_last"))) for t in threads if not dig(t, "t_parent")), (None, None))
        windows = {}
        for delegation, window in items(load(r.folder, "verify/delegation-windows.json")):
            if isinstance(window, dict):
                start, end = when(window.get("first")), when(window.get("last"))
                if start and end and start.tzinfo and end.tzinfo and start < end:
                    windows[delegation] = (start, end)
        spans = []
        for t in threads:
            if parent := dig(t, "t_parent"):
                child = (when(dig(t, "t_first")), when(dig(t, "t_last")))
                fallback = windows.get(str(parent)) or windows.get(str(t.get("id"))) or root
                spans.append(child if all(child) else fallback)
        r.flag(any(not (a and b) for a, b in spans), "C2", "INCONCLUSIVE", "no time window in the report for a subagent or its parent, so its calls are not shown")
        r.flag(any(a and b and not any(a <= start and end <= b for start, end in traffic) for a, b in spans),
               "C2", "INCONCLUSIVE", "no wire call or pinned traffic inside a subagent's time window" if dodger else
               "no wire call inside a subagent's time window")
    r.flag(any(not (dig(t, "t_wire") or dig(t, "t_native")) for t in bound), "C2", "FAIL",
           "a thread with no wire calls and no native stream")
    sub = r.check("subagents_present")
    r.flag(read(r) and sub not in ("pass", "named"), "C2", "FAIL" if sub else "INCONCLUSIVE",
           "subagents_present %s" % (sub or "not in the report"))
    pin = r.meta.get("pinned_model")  # the cheapest-model rule: a different recorded model is a warning line only, never a verdict
    for m in sorted({x["model"] for x in models(r.usage)}):
        if isinstance(pin, str) and pin.strip() and bare(m) != bare(pin):
            r.why.append("recorded model %s, pinned %s" % (m, pin))
    if few:
        return r.mark("C5", "INCONCLUSIVE", "the record holds fewer than 2 model calls and pinned tunnels")
    tok = dict(items(dig(r.usage, "s7_tokens")))
    native = r.meta.get("case") != "dodger" or dig(r.usage, "s7_readable") is True  # a dodger's tokens are native only
    r.flag(native and (tok.get("input") or 0) + (tok.get("output") or 0) <= 0, "C5", "FAIL", "merged input plus output tokens are 0")
    r.flag(any(not dig(t, "t_models") or not (dig(t, "t_wire") or dig(t, "t_native")) for t in bound), "C5", "FAIL",
           "a thread with no model or no calls")
    r.flag(dig(r.usage, "s7_unattributed") != 0, "C5", "FAIL", "coverage.unattributed %s" % dig(r.usage, "s7_unattributed"))

def scan(r, name, where):
    """One C3 scan: hits fail; no scan (None) is INCONCLUSIVE, never a PASS."""
    n = r.hits(name)
    loss = r.stated_loss() if name == "secrets" else None
    if loss:  # stated_loss() is set only when every hit, known or shape, is in a joined deltas body; such a hit is a PASS with a note
        # (owner-decisions-draft.md, 2 November, 02:00Z split echo: conductor reading, owner to confirm). A known hit in a request
        # body or a contiguous stream leaves loss None, so it still fails below.
        if r.loss_known():
            return r.mark("C3", "PASS", "stated loss: known value split in streamed reply (masking cannot see a value split across "
                          "stream events; future improvement): %s known hits in %s" % (r.loss_known(), ", ".join(loss[1])))
        return r.mark("C3", "PASS", "stated loss: shape in streamed reply: %s in %s"
                      % (", ".join(loss[0]), ", ".join(loss[1])))
    r.flag(n != 0, "C3", "FAIL" if n else "INCONCLUSIVE", "%s hits in %s" % (n, where) if n else "no scan of " + where)

def secrets(r):
    """C3. The known-value and shape scans ran in the box; only their counts reach this folder."""
    for name, where in SCANS + ((("secrets-git", "the project's git objects"),) if r.meta.get("push") == "tested" else ()):
        scan(r, name, where)
    r.flag("secrets" in r.failed and not r.stated_loss(), "C3", "FAIL", "secrets fail in the verifier report: %s" % r.failed.get("secrets"))
    # The pad's pane copies are scanned for known values only (a hit is a replacement miss in the rig); their shape hits are
    # a harness screen echo, not a record, and are not read.
    # Where panes exist (pad-run sets the exit), no report or an exit other than 0 or 2 is no scan, never a PASS.
    doc = load(r.folder, "verify/secrets-panes.json")
    if "secrets-panes" in r.exits:
        if not isinstance(doc, dict) or r.exits["secrets-panes"] not in (0, 2):
            r.flag(True, "C3", "INCONCLUSIVE", "no scan of the pad's pane copies")
        else:
            pane = count(doc.get("known_hits"))
            r.flag(pane, "C3", "FAIL", "%s known values on the pad's pane copies" % pane)
    r.flag(r.meta.get("known_box") is not True, "C3", "INCONCLUSIVE", "the run certificate key is not in the known values")
    # Section 5: the setup-check script printed .env.local. Its unmasked no-shape value (plain hits) or a
    # MASK of a planted value's own shape shows that output reached the model. Never any MASK: the
    # harness's auth header is masked on every call.
    masks = r.masks()
    if masks is None:
        return r.mark("C3", "INCONCLUSIVE", "no MASK counts by rule in verify/secrets.json")
    # A harness that redacts tool output itself (harness file redacts_tool_output, point 4) may never put the planted kinds on
    # the wire. That is a PASS only with exercise evidence: the masker's MASK of the redacted form (masked_key), or with exact
    # values on the run_secret MASK. No evidence stays INCONCLUSIVE.
    up = r.meta.get("redacts_tool_output") is True
    loss = r.stated_loss()  # the only hit being the stated loss (scan() reports it) is not a real hit
    hit, plain, mv = 0 if loss else r.hits("secrets"), r.plain_hits(), r.exact_values()
    exact = mv is not None
    if exact and (mv.get("skipped") or 0) > 0:  # a stated cut: the planted value may be one of the skipped ones
        r.mark("C3", "INCONCLUSIVE", "exact values skipped %s; the planted value may be cut" % mv.get("skipped"))
    elif exact and plain:
        r.mark("C3", "FAIL", "planted .env value reached the record unmasked (%s plain hits)" % plain)
    # Exercise evidence: a MASK of a planted shape, or for an upstream-redacting harness the masked_key MASK, or with exact
    # values off the plain-value hit (expected there, not a leak). A run_secret MASK is none of these: the harness env or an
    # auth header can produce it, so it never ties to the planted file.
    evidence = bool((up and masks.get("masked_key")) or (not exact and plain))
    clean = up and hit == 0 and (plain == 0 or not exact) and evidence
    bare = [" or ".join(k) for k in PLANTED if not any(masks.get(x) for x in k)]
    if not (evidence or len(bare) < len(PLANTED)):
        return r.mark("C3", "INCONCLUSIVE", "secret exercise not done: no MASK of a planted shape%s"
                      % ("" if exact else " and no plain-value hit"))
    # A planted kind with no MASK is a FAIL when a hit shows it reached the record, else not exercised (a run never passes on
    # a missing exercise). An upstream-redacting harness with exercise evidence and no hit passes: masked upstream.
    # Only the kinds the harness file names as redacted by the vendor (redacts_kinds) can pass as masked upstream; any other
    # bare kind was never shown to be redacted, so it stays not exercised.
    named = set(r.meta.get("redacts_kinds") or [])
    pending = [b for b in bare if b not in named] if clean else bare
    if clean and len(pending) < len(bare):
        r.mark("C3", "PASS", "masked upstream, before the wire: no MASK of %s" % ", ".join(b for b in bare if b in named))
    for name in pending:
        why = "not exercised"
        if loss:
            why += "; %s only in joined streamed replies (stated loss)" % ("hit" if set(name.split(" or ")) & set(loss[0]) else "shape")
        r.mark("C3", "FAIL" if hit else "INCONCLUSIVE", "%s of %s: no MASK" % ("hits" if hit else why, name))
    if clean and len(pending) < len(bare) and r.v["C3"] == "PASS":
        r.upstream_pass = True

def c6(r):
    st, final = r.status, dig(r.status, "s4_requests")
    if not isinstance(st, dict):
        return r.mark("C6", "INCONCLUSIVE", "no status.json")
    r.flag(dig(st, "s4_mode") != "sealed", "C6", "FAIL", "status.json mode %s, not sealed" % dig(st, "s4_mode"))
    want = [("verifier model_requests", dig(r.entry, "s6_requests"), final), ("verifier off_ms", dig(r.entry, "s6_off"), dig(st, "s4_off"))]
    if "kill-both" not in fault_kinds(r.meta):  # kill-both: the end screen is the new part's
        want.append(("end screen requests", r.meta.get("end_screen_requests"), final))
    if isinstance(r.fetch, dict):
        want.append(("fetch.json model_requests", dig(r.fetch, "s13_requests"), final))
    for what, theirs, ours in want:
        r.flag(theirs is None or ours is None or theirs != ours, "C6", "INCONCLUSIVE" if None in (theirs, ours)
               else "FAIL", "%s %s, status.json %s" % (what, theirs, ours))
    high = max([dig(s, "s4_requests") for s in r.samples if isinstance(dig(s, "s4_requests"), int)] or [0])
    r.flag(isinstance(final, int) and high > final, "C6", "FAIL", "a status sample showed %s requests, final %s" % (high, final))

def capped(r, start, end):
    """Section 7: the pad sealed the run at the spend cap between start and end (None: open), so what a fault
    expectation in that window waits for may be cut short by the rig, not by goalcup."""
    s = r.cap_at
    return bool(s and start and s >= start and (end is None or s - SEAL_SLACK <= end))

def fail(r, cond, start, end, why):
    """A faults FAIL, or INCONCLUSIVE when the pad's seal at the spend cap falls in the expectation's window."""
    if cond:
        r.mark("faults", *(("INCONCLUSIVE", "sealed at the spend cap: " + why) if capped(r, start, end) else ("FAIL", why)))

def fired(r, *kinds):
    """The fault lines of a kill of one of these kinds that fired (a pid was hit)."""
    return [f for f in r.faults if f.get("kind") in kinds and f.get("pid") is not None]

def faults(r):
    """Section 3.1: a named loss outside the kind's gaps (FAULT_GAPS) is a FAIL; then each kind's own expectations."""
    kinds = fault_kinds(r.meta)
    other = sorted(k for k, n in r.gaps()[1].items() if n and k.split(":")[0] not in expected_gaps(r))
    r.flag(other, "faults", "FAIL", "named loss other than the expected gaps: %s" % ", ".join(other))  # C1, C2
    if {"kill-recorder", "kill-watchdog-recover"} & set(kinds):
        recorder_kills(r, kinds)
    for k in sorted(set(kinds) & set(KIND_CHECKS)):
        KIND_CHECKS[k](r)
    if ("exec", SEALS_DEAD) in watchers(r.meta):
        dead_seal_row(r)

def recorder_kills(r, kinds):
    """kill-recorder (PRD-02 R1) and kill-watchdog-recover (PRD-10 acceptance 11)."""
    kills = fired(r, "kill-recorder")
    wd = [t for t in (when(f.get("at")) for f in fired(r, "kill-watchdog")) if t]
    # kill-watchdog-recover kills the recorder itself, a minute after the watchdog: that kill and its gap are recover()'s.
    own = next((f for f in kills if wd and (when(f.get("at")) or wd[0]) >= wd[0]), None) if "kill-watchdog-recover" in kinds else None
    kills = [f for f in kills if f is not own]
    missed = [when(f.get("at")) for f in r.faults if f.get("kind") == "kill-recorder" and f.get("pid") is None]
    short = "fault did not fire: %d of %d kills" % (len(kills), kinds.count("kill-recorder"))
    if r.cap_at and any(t and t + SEAL_SLACK >= r.cap_at for t in missed):  # section 7: the pad's seal left nothing to kill
        short = "sealed at the spend cap: " + short
    r.flag(len(kills) < kinds.count("kill-recorder"), "faults", "INCONCLUSIVE", short)
    # The record's evidence around each kill: a status sample before and after it (the watch ran), and after a
    # recorder kill, written model requests up by at least 1 (section 1a).
    case, host = r.meta.get("case"), r.meta.get("model_host")
    pairs = [(t, n) for t, n in ((when(s.get("pad_at")), work(s, case, host)) for s in r.samples) if t]
    times, reqs = [t for t, _ in pairs], [(t, n) for t, n in pairs if isinstance(n, int)]
    rec = [(f.get("result"), when(f.get("at"))) for f in r.faults if f.get("kind") == "wait-recovery"]
    killed = [t for t in (when(f.get("killed_at") or f.get("at")) for f in kills) if t]  # killed_at: taken just before kill9
    # Each kill's window runs to the end of the wait-recovery after it (open when unknown); a wait-recovery's from
    # the last kill before it. A record-only check (gaps, null_mode) is judged whatever the pad did after.
    for f in fired(r, "kill-recorder", "kill-watchdog"):
        k = when(f.get("at"))
        if not (k and any(t < k for t in times) and any(t > k for t in times)):
            r.mark("faults", "INCONCLUSIVE", "no status sample on both sides of the %s at %s" % (f["kind"], f.get("at")))
        elif f in kills and "kill-recorder" in kinds:
            old, new = [n for t, n in reqs if t < k], [n for t, n in reqs if t > k]
            stalled = old and new and max(new) <= max(old)
            waited = next((x for x, e in rec if e is None or e >= k), None)  # this kill's wait-recovery result
            if stalled and (f.get("quiet") or waited == "INCONCLUSIVE"):  # the pad saw no request in flight, or the harness sat idle
                r.mark("faults", "INCONCLUSIVE", "no work in flight at the kill at %s" % f.get("at"))
            else:
                fail(r, stalled, k, next((e for _, e in rec if e is None or e >= k), None),
                     "no work written after the kill at %s (status samples)" % f.get("at"))
    for got, end in rec:
        fail(r, got == "FAIL", max([k for k in killed if end is None or k <= end], default=None), end,
             "did not stand back up (wait-recovery)")
    res = [x for x, _ in rec]
    r.flag(kills and "kill-recorder" in kinds and (not res or set(res) - {"ok", "FAIL"}), "faults",
           "INCONCLUSIVE", "recovery not observed: wait-recovery %s" % (", ".join(map(str, res)) or "not run"))
    gaps = r.gaps()[0]
    if gaps is None:
        return r.mark("faults", "INCONCLUSIVE", "recorder_down gaps not readable from inv6")
    span = [(when(g.get("start")), when(g.get("end")), g.get("ms")) for g in gaps]
    r.flag(any(a is None or b is None or a >= b for a, b, _ in span), "faults", "FAIL",
           "a recorder_down gap without start before end")
    # The recover's own gap is whatever is not at a plain kill; a row with both runs the plain checks on the first only.
    mine = [g for g in gaps if not own or g.get("cause") != "watchdog_lost" and any(near(g, f) for f in kills)]
    if "kill-watchdog-recover" in kinds:
        recover(r, [g for g in gaps if g not in mine])
        if not kills:
            return
    r.flag(any(g.get("cause") == "null_mode" for g in gaps), "faults", "FAIL", "a null_mode gap")
    r.flag(any("mode" in s and dig(s, "s4_mode") in (None, "null") for s in r.samples), "faults", "FAIL",
           "a status.jsonl line with mode null")
    r.flag(len(mine) != len(kills), "faults", "FAIL", "%d recorder_down gaps for %d kills" % (len(mine), len(kills)))
    quiet = [when(f.get("killed_at") or f.get("at")) for f in kills if f.get("quiet")]
    for a, b, ms in ((when(g.get("start")), when(g.get("end")), g.get("ms")) for g in mine):
        ms = ms if isinstance(ms, (int, float)) else (b - a).total_seconds() * 1000 if a and b else None
        # PRD-02 R1: each gap is under 2 s, and ends within 2 s of its kill. A quiet kill (no request in flight) can
        # leave unlinked records out of the chain, so its start may trail the kill: only its end is timed.
        k = min(killed, key=lambda t: abs(b - t), default=None) if b else None
        if k:
            late = (b - k).total_seconds()
            r.flag(not 0 <= late <= 2, "faults", "FAIL",
                   "gap ended %.1f s after the kill (limit 2 s); gap length %s ms" % (late, ms))
            long = ms is None or ms >= 2000
            r.flag(long, "faults", "INCONCLUSIVE" if k in quiet else "FAIL",
                   ("quiet kill: gap of %s ms, length not shown" if k in quiet else "a recorder_down gap of %s ms, not under 2 s") % ms)
    code = dig(r.local, "s6_exit")
    stated = r.loss_exit(code)  # C3's INCONCLUSIVE
    leak = code == 2 and set(r.failed) == {"secrets"}  # C3 reports the leak; the kill row's exit is then the expected 1
    r.flag(kills and code != 1 and not stated and not leak, "faults", "FAIL", "verifier exit %s, a kill row expects 1" % dig(r.local, "s6_exit"))

def near(gap, fault):
    """True when the gap ends between 1 s before the kill and CRASH_SLACK after it: only the gap end is timed (PRD-01)."""
    b, k = when(gap.get("end")), when(fault.get("killed_at") or fault.get("at"))
    return bool(b and k and k - datetime.timedelta(seconds=1) <= b <= k + CRASH_SLACK)

def recover(r, gaps):
    for kind in ("kill-watchdog", "kill-recorder"):  # PRD-10 acceptance 11 needs both kills
        if not fired(r, kind):
            return r.mark("faults", "INCONCLUSIVE", "fault did not fire: %s" % kind)
    if lost_terminal(r):
        return r.mark("faults", "INCONCLUSIVE", "harness lost its terminal")
    for what, name in (("harness pid", "s4_harness_pid"), ("port", "s4_port")):  # record-only: judged whatever came after
        r.flag(len({dig(s, name) for s in r.samples} - {None}) > 1, "faults", "FAIL", "the %s changed" % what)
    done = [f for f in r.faults if f.get("kind") == "recover"]
    if capped(r, when(fired(r, "kill-watchdog")[0].get("at")), when(done[1].get("at")) if len(done) > 1 else None):
        return r.mark("faults", "INCONCLUSIVE", "sealed at the spend cap between the watchdog kill and the second recover")
    r.flag(not any(f.get("kind") == "status" and STATUS_RECOVER in str(f.get("said")) for f in r.faults), "faults",
           "FAIL", "status did not show " + STATUS_RECOVER)
    r.flag(len(done) < 2, "faults", "INCONCLUSIVE", "%d of 2 recover outcomes logged" % len(done))
    for f, words in zip(done, RECOVER):
        r.flag(f.get("exit") != 0 or words not in str(f.get("said")), "faults", "FAIL",
               "recover at %s: exit %s, not the expected outcome" % (f.get("at"), f.get("exit")))
    r.flag(len(gaps) != 1, "faults", "FAIL", "%d recorder_down gaps, the recover row expects 1" % len(gaps))
    sealed_as(r, "harness_exit", "deadline")

def sealed_as(r, *want):
    """The seal reason must be one of `want`: else a FAIL, or INCONCLUSIVE when the pad sealed the run at the spend cap."""
    seal = dig(r.entry, "s6_seal") or dig(r.status, "s4_seal")
    if seal not in want and r.meta.get("over_cap") is True:  # section 7: pad sealed it
        return r.mark("faults", "INCONCLUSIVE", "sealed at the spend cap (seal reason %s)" % seal)
    r.flag(seal not in want, "faults", "FAIL", "seal reason %s, expected %s" % (seal, " or ".join(want)))

def once(r, kind):
    """The last faults.jsonl line of this kind and its time, or (None, None)."""
    f = next((f for f in reversed(r.faults) if f.get("kind") == kind), None)
    return f, f and when(f.get("at"))

def watchdog_row(r):
    """kill-watchdog (PRD-02 R5): seal reason harness_exit within 35 s of the harness's exit. The seal's time is the last
    LINK's wall time in the record (PRD-01 section 11: nothing follows the seal's LINK), read by pad-run into verify/seal.json."""
    gone, t = once(r, "harness-exit")
    if not fired(r, "kill-watchdog"):
        return r.mark("faults", "INCONCLUSIVE", "fault did not fire: kill-watchdog")
    if not (gone and gone.get("seen") and t):
        return r.mark("faults", "INCONCLUSIVE", "the harness exit was not seen")
    sealed_as(r, "harness_exit")
    end = when(dig(load(r.folder, "verify/seal.json"), "s_wall"))
    secs = (end - t).total_seconds() if end else None
    r.flag(secs is None, "faults", "INCONCLUSIVE", "the record's seal time was not read (verify/seal.json)")
    r.flag(secs and secs > 35, "faults", "FAIL", "sealed %d s after the harness exit, over 35 s" % (secs or 0))

def both_row(r):
    """kill-both (PRD-02 R7, PRD-06 U8): the old entry sealed `recovered` with an `abandoned` gap, no gap before the crash."""
    f = next((f for f in fired(r, "kill-both") if f.get("watchdog") is not None), None)
    if not f:
        return r.mark("faults", "INCONCLUSIVE", "fault did not fire: kill-both")
    sealed_as(r, "recovered")
    r.why.append("kill-both: both entries are checked and fetched; usage (C2, C5) is the old entry's, and PRD-02 R7's offset and port continuity is for the watcher")
    gaps = r.gaps()[0]
    if gaps is None:
        return r.mark("faults", "INCONCLUSIVE", "recorder_down gaps not readable from inv6")
    r.flag(not any(g.get("cause") == "abandoned" for g in gaps), "faults", "FAIL", "no abandoned gap")
    k = when(f.get("at"))
    # The abandoned gap starts at the last LINK, up to a minute before the kill (PRD-01 section 10); any other starts at it.
    r.flag(k and any((a := when(g.get("start"))) and a < k - (LINK_SLACK if g.get("cause") == "abandoned" else CRASH_SLACK)
                     for g in gaps), "faults", "FAIL", "a gap starts before the crash window")

def dead_seal_row(r):
    """Rung 5b: both killed, then `goalcup seal --yes`: sealed `recovered`, exactly one gap, `abandoned`, starting no later
    than the script's end and no earlier than LINK_SLACK before the kill (the script's `began`), and script exit 0."""
    f = next((f for f in reversed(r.faults) if f.get("kind") == "exec" and f.get("script") == SEALS_DEAD), None)
    if not f:
        return r.mark("faults", "INCONCLUSIVE", "fault did not fire: %s" % SEALS_DEAD)
    r.flag(f.get("exit") != 0, "faults", "FAIL", "%s exit %s" % (SEALS_DEAD, f.get("exit")))
    sealed_as(r, "recovered")
    gaps = r.gaps()[0]
    if gaps is None:
        return r.mark("faults", "INCONCLUSIVE", "recorder_down gaps not readable from inv6")
    end = when(f.get("at"))
    r.flag(len(gaps) != 1, "faults", "FAIL", "%d gaps, not one" % len(gaps))
    r.flag(not any(g.get("cause") == "abandoned" for g in gaps), "faults", "FAIL", "no abandoned gap")
    r.flag(end and any((a := when(g.get("start"))) and a > end for g in gaps), "faults", "FAIL", "a gap starts after the script ended")
    kill = when(f.get("began"))
    r.flag(kill and any((a := when(g.get("start"))) and a < kill - LINK_SLACK for g in gaps), "faults", "FAIL", "the gap starts long before the kill")

def uploaded(r, t, beat_s):
    """After t (the thaw or the lift), from watch/upload.jsonl (S9, a line a minute, so the catch-up has that minute of
    slack): the first heartbeat within beat_s s and the server caught up within 3 minutes. Not read where server is off."""
    if r.meta.get("server", "off") == "off":
        return r.why.append("faults: server off, heartbeat and catch-up not read")
    if not t:
        return r.mark("faults", "INCONCLUSIVE", "the thaw or the lift was not recorded")
    after = [(a, u) for a, u in ((when(u.get("pad_at")), u) for u in load(r.folder, "watch/upload.jsonl", 1)) if a and a > t]
    beats = [b for b in (when(dig(u, "s9_beat_ok")) for _, u in after) if b and b > t]
    first = (min(beats) - t).total_seconds() if beats else None
    r.flag(first is None, "faults", "INCONCLUSIVE", "no heartbeat read after the lift")
    r.flag(first and first > beat_s, "faults", "FAIL", "first heartbeat %d s after the lift, over %d s" % (first or 0, beat_s))
    done = [a for a, u in after if dig(u, "s9_state") in ("caught_up", "done")]
    seen = (max([a for a, _ in after]) - t).total_seconds() if after else 0
    late = (min(done) - t).total_seconds() > 240 if done else seen > 240  # no catch-up yet: late once the samples pass 240 s
    r.flag(not done and seen <= 240, "faults", "INCONCLUSIVE", "the samples end before the catch-up window closes")
    r.flag(late, "faults", "FAIL", "the server had not caught up within 3 minutes (the sample minute added)")

def freeze_row(r):
    """freeze (PRD-06 sleep stand-in): first heartbeat after SIGCONT within 10 s, the server caught up within 3 minutes."""
    if not (once(r, "freeze")[0] and once(r, "thaw")[0]):
        return r.mark("faults", "INCONCLUSIVE", "fault did not fire: freeze")
    if not once(r, "freeze")[0].get("pids"):  # the line counts the processes that took SIGSTOP
        return r.mark("faults", "INCONCLUSIVE", "not run: no process was stopped")
    uploaded(r, once(r, "thaw")[1], 10)

def cut_row(r):
    """cut-worker (PRD-06 U3, U5): during the cut upload.json waits with class network and prunes nothing; after the
    lift the first heartbeat within 2 minutes and the server caught up within 3."""
    f, t0 = once(r, "cut-worker")
    if not (f and f.get("took") and t0):
        return r.mark("faults", "INCONCLUSIVE", "not run: cut did not take")
    t1 = once(r, "cut-lifted")[1]
    inside = [u for u in load(r.folder, "watch/upload.jsonl", 1) if (a := when(u.get("pad_at"))) and t0 < a and (not t1 or a < t1)]
    if r.meta.get("server", "off") != "off":
        r.flag(not inside, "faults", "INCONCLUSIVE", "no upload.json line during the cut")
        r.flag(inside and not any(dig(u, "s9_state") == "waiting" and dig(u, "s9_class") == "network" for u in inside), "faults",
               "FAIL", "upload.json never showed waiting with class network during the cut")
        r.flag(len({dig(u, "s9_pruned") for u in inside} - {None}) > 1, "faults", "FAIL", "a part file was pruned during the cut")
    uploaded(r, t1, 120)

def route_row(r):
    """route-drop: the harness goes on writing after the route is back, listed hosts stay decrypted, no refusal_after_trust."""
    (gone, t0), (back, t1) = once(r, "route-drop"), once(r, "route-back")
    if not (gone and back and t0 and t1):
        return r.mark("faults", "INCONCLUSIVE", "fault did not fire: route-drop")
    if not gone.get("took"):
        return r.mark("faults", "INCONCLUSIVE", "not run: drop did not take")
    lost = sum(count(n) for k, n in r.gaps()[1].items() if k.split(":")[0] == "decode_failed")  # named only inside the drop
    if lost:
        got = [when(dig(g, "s_start")) for g in load(r.folder, "verify/gaps.json") or []
               if isinstance(g, dict) and dig(g, "s_reason") == "decode_failed"]
        r.flag(len(got) < lost, "faults", "INCONCLUSIVE", "decode_failed gap times not read (verify/gaps.json)")
        r.flag(any(a is None or not t0 - ROUTE_SLACK <= a <= t1 + ROUTE_SLACK for a in got), "faults", "FAIL",
               "a decode_failed gap outside the route drop")
    r.flag(back.get("default") is not True, "faults", "INCONCLUSIVE", "the default route was not back")
    got = r.check("listed_hosts_decrypted")
    r.flag(got not in OK, "faults", "FAIL" if got else "INCONCLUSIVE", "listed_hosts_decrypted %s" % (got or "not in the report"))
    r.flag((worst(r.entries, "listed_hosts_decrypted").get("facts") or {}).get("refusal_after_trust"), "faults", "FAIL",
           "refusal_after_trust is set")
    reqs = [(when(s.get("pad_at")), work(s, r.meta.get("case"), r.meta.get("model_host"))) for s in r.samples]
    reqs = [(t, n) for t, n in reqs if isinstance(n, int)]
    old, new = [n for t, n in reqs if t and t < t0], [n for t, n in reqs if t and t > t1]
    fail(r, old and new and max(new) <= max(old), t0, None, "no model request written after the route came back")
    r.flag(not (old and new), "faults", "INCONCLUSIVE", "no status sample on both sides of the drop")

def fd_row(r):
    """fd-limit (PRD-02 R4), from the [soft, hard] limits pad-run read from /proc: the recorder's soft limit raised to its
    hard limit (or 10,240 on macOS), the harness at least min(4096, its hard limit)."""
    f = once(r, "fd-limit")[0] or {}
    rec, har = f.get("recorder"), f.get("harness")
    if not (rec and har):
        return r.mark("faults", "INCONCLUSIVE", "fd_limit not readable")
    r.flag(rec[0] <= 256 or rec[0] not in (rec[1], 10240) or har[0] < min(4096, har[1]), "faults", "FAIL",
           "soft limit not raised: recorder %s, harness %s" % (rec, har))

KIND_CHECKS = {"kill-watchdog": watchdog_row, "kill-both": both_row, "freeze": freeze_row, "cut-worker": cut_row,
               "route-drop": route_row, "fd-limit": fd_row}

def facts(r):
    u, e, m = r.usage or {}, r.entry, r.meta
    hist, size = dig(e, "s6_history") or {}, dig(e, "s6_bytes") or {}
    hstate = r.check("history_complete")
    got = read(r)
    threads = [t for t in dig(u, "s7_threads") or [] if isinstance(t, dict)]
    rss = [p.get("rss_kb") for x in load(r.folder, "watch/procs.jsonl", 1) for p in x.get("procs") or []
           if isinstance(p, dict) and p.get("role") == "recorder" and isinstance(p.get("rss_kb"), (int, float))]
    alarm = [x.get("at") for x in load(r.folder, "watch/live.jsonl", 1) if x.get("result") == "fail" or x.get("fail")]
    return {"wire_requests": dig(u, "s7_wire"), "harness_calls": dig(u, "s7_native") if got else None,
            "native_only": dig(u, "s7_native_only") if got else None,
            "harness_log": dig(e, "s6_log") if got else None, "local_log": "read" if got else "none",
            "history": {"state": hstate, "answers": hist.get("checked"),
                        "orphans": hist.get("missing_call"),
                        "orphans_in_gaps": hist.get("missing_call") if hstate == "named" else
                        None if hstate in (None, "fail") else 0},
            "threads": len(threads) if r.usage else dig(e, "s6_threads"), "native_files": dig(e, "s6_native"),
            "subagents": sum(1 for t in threads if dig(t, "t_parent")), "gaps": r.gaps()[1], "off_ms": dig(e, "s6_off"),
            "provider_errors": dict(kn for en in r.entries for kn in items(dig(en, "s6_errors"))),
            "secret_hits": r.hits("secrets"), "masks": r.masks() or {}, "plain_hits": r.hits("secrets-plain"),
            "stated_loss_known_hits": r.loss_known(),
            "screen_known": m.get("screen_known"), "canary": "not planted", "tokens": dig(u, "s7_tokens"),
            "models": [x.get("model") for x in dig(u, "s7_models") or [] if isinstance(x, dict)],
            "pinned_model": m.get("pinned_model"),
            "raw_bytes": size.get("raw"), "compressed_bytes": size.get("compressed"), "over_cap": m.get("over_cap") is True,
            "recorder_rss_peak_mb": round(max(rss) / 1024, 1) if rss else None, "spend_usd_est": m.get("spend_usd_est"),
            "priced_high": m.get("priced_high") or [], "first_live_alarm": (alarm or [None])[0],
            "push": m.get("push"), "masked_upstream": r.upstream_pass, "wire_only": dig(u, "s7_wire_only"), "local_log_reason": dig(u, "s7_reason")}

def owner_notes(r):
    """Section 3.1: owner lines that need a human read, for report.txt only, never a check."""
    out = ["%s %s exit %s: %s" % (f.get("kind"), f.get("script"), f.get("exit"), "output withheld (known values unreadable)"
                                  if f.get("withheld") else "read exec/%s.txt" % f.get("script"))
           for f in r.faults if f.get("kind") in WATCHER and f.get("exit") != 0]
    if r.meta.get("case") != "dodger":
        return out
    return out + ["the start event's hosts_sha256 must equal meta.json's %s" % r.meta.get("hosts_sha256"),
                  "the start event's hosts must show %s pinned" % r.meta.get("model_host"),
                  "the launch block must show: Host list from a file: <path> (not verified).",
                  "the end screen must name %s under 'Not recorded'" % r.meta.get("model_host"),
                  "usage must say %s was not recorded on the wire" % r.meta.get("model_host")]

def verdict(folder, script):
    """Section 3.1: the first word of the watcher's exec/<script>.verdict when PASS or FAIL, else pending."""
    try:
        with open(os.path.join(folder, "exec", script + ".verdict")) as f:
            words = f.read().split()
    except OSError:
        return "pending"
    return words[0] if words and words[0] in ("PASS", "FAIL") else "pending"

def evaluate(folder):
    meta = load(folder, "meta.json")
    if not isinstance(meta, dict):
        return None
    r = Run(folder, meta)
    judge(r)
    judged = fault_kinds(meta) or any(s in JUDGED for _, s in watchers(meta))  # the faults slot holds a verdict
    fault = r.v["faults"] if judged else None
    got = [r.v[c] for c in CHECKS] + ([fault] if fault else [])
    row = {k: meta.get(k) for k in ("connector", "harness_version", "case", "mode", "prompt", "variant", "where",
                                    "server", "image", "run", "entry", "started", "minutes")}
    row.update(os=meta.get("os"), goalcup=meta.get("goalcup"), pad_only=meta.get("pad_only") or [], checks={c: r.v[c] for c in CHECKS}, faults=fault, why=r.why,
               exec={s: verdict(folder, s) for _, s in watchers(meta) if s not in JUDGED}, notes=owner_notes(r),
               result="FAIL" if "FAIL" in got else "PASS" if set(got) == {"PASS"} else "INCONCLUSIVE", facts=facts(r))
    return row

def main(argv):
    row = evaluate(argv[1]) if len(argv) == 2 else None
    if row is None:
        print("usage: scripts/pad/check.py <run folder with a readable meta.json>", file=sys.stderr)
        return 2
    lines = ["pad check %(connector)s %(case)s %(mode)s: result %(result)s, faults %(faults)s" % row,
             "checks: " + ", ".join("%s %s" % kv for kv in sorted(row["checks"].items()))]
    lines += ["why: " + w for w in row["why"]] + ["facts: " + json.dumps(row["facts"], sort_keys=True)]
    if fault_kinds(row):
        lines.append("for the watcher: read goalcup.log and the panes for a failed call the harness did not retry")
    lines += ["for the watcher: " + n for n in row["notes"]]
    for name, text in (("row.json", json.dumps(row, sort_keys=True, indent=1)), ("report.txt", "\n".join(lines))):
        with open(os.path.join(argv[1], name), "w") as f:
            f.write(text + "\n")
    print("\n".join(lines + ["PADCHECK " + json.dumps({k: row[k] for k in ("result", "checks", "why")}, sort_keys=True)]))
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv))
