// Configuration guards and the SupabaseDb request shape (against a stubbed fetch: no Supabase here).

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, test } from "node:test";
import { getDb, readConfig } from "../src/context.ts";
import { SupabaseDb } from "../src/db-supabase.ts";
import type { Env } from "../src/env.ts";
import { ApiError } from "../src/errors.ts";
import { NOTES_MAX, NOTE_MAX_CHARS } from "../src/notes.ts";
import { REPO_URL, parseSafeUint, versionTriple } from "../src/util.ts";
import { credentialFor, openBody } from "./helpers/client.ts";
import { inProcess } from "./helpers/inproc.ts";

const baseEnv = { EVENT_ID: "cup", PRACTICE_EVENT_ID: "practice", TRACES: {} } as unknown as Env;

/** Run `fn` with console.error captured; returns what was logged. */
async function captureErrors(fn: () => Promise<unknown>): Promise<string> {
  const lines: string[] = [];
  const real = console.error;
  console.error = (...args: unknown[]) => void lines.push(args.map(String).join(" "));
  try {
    await fn();
  } catch {
    // the caller asserts on the rejection separately
  } finally {
    console.error = real;
  }
  return lines.join("\n");
}

test("the default database backend is supabase, and it refuses to start without its secrets", async () => {
  const logged = await captureErrors(() => getDb({ ...baseEnv }));
  assert.match(logged, /SUPABASE_URL/); // the detail is in the log...
  await assert.rejects(getDb({ ...baseEnv }), (e) => e instanceof ApiError && e.code === "misconfigured" && !/SUPABASE/.test(e.message)); // ...not in the answer
});

test("the local backend needs nothing else to start", async () => {
  await getDb({ ...baseEnv, DB_BACKEND: "local" });
});

test("an unknown backend is refused", async () => {
  await captureErrors(async () => {
    await assert.rejects(getDb({ ...baseEnv, DB_BACKEND: "sqlite" }), ApiError);
  });
});

test("config defaults and validation", () => {
  assert.deepEqual(readConfig(baseEnv), {
    eventId: "cup",
    nextEvent: undefined,
    eventNote: undefined,
    nextEventNote: undefined,
    practiceEventId: "practice",
    testEventId: undefined,
    runSeconds: 168 * 3600,
    practiceRunSeconds: 600,
    practiceMaxBytes: 1073741824,
    closeAfterSeconds: 86400,
    startWindow: undefined,
    githubCheck: false,
    minCompetitionVersion: { kind: "none" },
    advisories: [],
  });
  assert.equal(readConfig({ ...baseEnv, RUN_HOURS: "2" }).runSeconds, 7200);
  assert.equal(readConfig({ ...baseEnv, PRACTICE_RUN_MINUTES: "30" }).practiceRunSeconds, 1800);
  assert.throws(() => readConfig({ ...baseEnv, PRACTICE_RUN_MINUTES: "0" }), ApiError);
  assert.throws(() => readConfig({ ...baseEnv, PRACTICE_EVENT_ID: undefined as unknown as string }), (e) => e instanceof ApiError && e.code === "misconfigured");
  assert.throws(() => readConfig({ ...baseEnv, PRACTICE_EVENT_ID: "../x" }), ApiError);
  assert.equal(readConfig({ ...baseEnv, GITHUB_CHECK: "on" }).githubCheck, true);
  assert.equal(readConfig({ ...baseEnv, GITHUB_CHECK: "yes" }).githubCheck, false);
  assert.throws(() => readConfig({ ...baseEnv, EVENT_ID: "../x" }), ApiError);
  assert.throws(() => readConfig({ ...baseEnv, RUN_HOURS: "0" }), ApiError);
  assert.throws(() => readConfig({ ...baseEnv, RUN_HOURS: "abc" }), ApiError);
});

test("RUN_SECONDS, CLOSE_AFTER_SECONDS and the start window are honoured only with the local backend", () => {
  const local = { ...baseEnv, DB_BACKEND: "local" };
  assert.equal(readConfig({ ...local, RUN_SECONDS: "3" }).runSeconds, 3);
  assert.equal(readConfig({ ...local, RUN_SECONDS: "3", RUN_HOURS: "1" }).runSeconds, 3);
  assert.equal(readConfig({ ...local, CLOSE_AFTER_SECONDS: "5" }).closeAfterSeconds, 5);
  assert.deepEqual(readConfig({ ...local, START_WINDOW_CLOSES: "2026-11-06T10:00:00Z" }).startWindow, { opens: null, closes: "2026-11-06T10:00:00Z" });
  assert.deepEqual(readConfig({ ...local, START_WINDOW_OPENS: "2026-11-06T08:00:00Z", START_WINDOW_CLOSES: "2026-11-06T10:00:00Z" }).startWindow, {
    opens: "2026-11-06T08:00:00Z",
    closes: "2026-11-06T10:00:00Z",
  });
  assert.throws(() => readConfig({ ...local, START_WINDOW_OPENS: "tomorrow" }), (e) => e instanceof ApiError && e.code === "misconfigured");
  // On any other backend their presence is a mistake, so the Worker refuses rather than ignoring them.
  for (const name of ["RUN_SECONDS", "CLOSE_AFTER_SECONDS"] as const) {
    assert.throws(() => readConfig({ ...baseEnv, [name]: "3" }), (e) => e instanceof ApiError && e.code === "misconfigured");
    assert.throws(() => readConfig({ ...baseEnv, DB_BACKEND: "supabase", [name]: "3" }), ApiError);
  }
  for (const name of ["START_WINDOW_OPENS", "START_WINDOW_CLOSES"] as const) {
    assert.throws(() => readConfig({ ...baseEnv, [name]: "2026-11-06T10:00:00Z" }), (e) => e instanceof ApiError && e.code === "misconfigured");
  }
  assert.throws(() => readConfig({ ...local, RUN_SECONDS: "0" }), ApiError);
  assert.throws(() => readConfig({ ...local, RUN_SECONDS: "x" }), ApiError);
});

test("TEST_APPROVAL_KEY is honoured only with the local backend or STAGING=on", () => {
  const key = { ...baseEnv, TEST_APPROVAL_KEY: "k" };
  readConfig({ ...key, DB_BACKEND: "local" });
  readConfig({ ...key, STAGING: "on" });
  readConfig({ ...key, DB_BACKEND: "supabase", STAGING: "on" });
  readConfig(baseEnv); // no key, nothing to refuse
  readConfig({ ...baseEnv, STAGING: "on" });
  for (const env of [key, { ...key, DB_BACKEND: "supabase" }, { ...key, STAGING: "yes" }, { ...key, STAGING: "off" }]) {
    assert.throws(() => readConfig(env), (e) => e instanceof ApiError && e.status === 500 && e.code === "misconfigured");
  }
});

test("repo_url shape", () => {
  assert.ok(REPO_URL.test("https://github.com/agentcommunity/goal-cup-proxy"));
  assert.ok(REPO_URL.test("https://github.com/a-b/c.d_e"));
  for (const bad of [
    "http://github.com/a/b",
    "https://github.com/a",
    "https://github.com/a/b/",
    "https://github.com/a/b/tree/main",
    "https://github.com/a/b?x=1",
    "https://gitlab.com/a/b",
    "https://github.com/a/b c",
    "https://github.com.evil.example/a/b",
    "https://github.com/a/..",
    "https://github.com/a/.",
    "https://github.com/a_b/c",
  ]) {
    assert.equal(REPO_URL.test(bad), false, bad);
  }
});

test("parseSafeUint is strict", () => {
  assert.equal(parseSafeUint("0"), 0);
  assert.equal(parseSafeUint("123"), 123);
  for (const bad of ["", "01", "-1", "1.5", "1e3", " 1", "99999999999999999", "0x10"]) assert.equal(parseSafeUint(bad), null, bad);
});

// ---- SupabaseDb against a stubbed fetch ---------------------------------------------------

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

function stubFetch(reply: (url: string, init: RequestInit) => Response) {
  const calls: { url: string; init: RequestInit }[] = [];
  globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
    const url = String(input);
    calls.push({ url, init: init ?? {} });
    return reply(url, init ?? {});
  }) as typeof fetch;
  return calls;
}

test("SupabaseDb calls public.goal_cup_* through PostgREST RPC with the dedicated key", async () => {
  const cred = { member_id: "member-uuid", run_id: null, mode: "practice", expires_at: "2026-11-06T10:05:00Z" };
  const calls = stubFetch(() => new Response(JSON.stringify(cred), { status: 200, headers: { "content-type": "application/json" } }));
  const db = new SupabaseDb("https://proj.supabase.example/", "sb_secret_test_key");
  assert.deepEqual(await db.credential("ab".repeat(32), "2026-11-06T09:06:00Z"), cred);
  const c = calls[0]!;
  assert.equal(c.url, "https://proj.supabase.example/rest/v1/rpc/goal_cup_upload_credential");
  assert.equal(c.init.method, "POST");
  const h = c.init.headers as Record<string, string>;
  assert.equal(h["content-profile"], undefined); // schema public: no profile header
  assert.equal(h["accept-profile"], undefined);
  assert.equal(h.apikey, "sb_secret_test_key");
  assert.equal(h.authorization, undefined); // the secret key goes on apikey only (H23)
  assert.deepEqual(JSON.parse(c.init.body as string), { p_credential_hash: "ab".repeat(32), p_now: "2026-11-06T09:06:00Z" });
});

test("SupabaseDb: unknown credential is null; errors become 502; odd answers become 502", async () => {
  const db = new SupabaseDb("https://p.example", "sb_secret_k");
  stubFetch(() => new Response("null", { status: 200 }));
  assert.equal(await db.credential("x", "t"), null);
  stubFetch(() => new Response('{"message":"boom"}', { status: 500 }));
  await assert.rejects(db.credential("x", "t"), (e) => e instanceof ApiError && e.status === 502);
  stubFetch(() => new Response('"surprise"', { status: 200 }));
  await assert.rejects(db.closeRun("m", "r0000000000000000", "2026-11-06T09:00:00Z"), (e) => e instanceof ApiError && e.status === 502);
  stubFetch(() => {
    throw new TypeError("network down");
  });
  await assert.rejects(db.credential("x", "t"), (e) => e instanceof ApiError && e.status === 502);
});

// ---- wrangler.toml ---------------------------------------------------------------------------

/** The tables of wrangler.toml with their `key = value` lines as written (strings unquoted). Enough for this file; not TOML. */
const WRANGLER = readFileSync(join(import.meta.dirname, "../wrangler.toml"), "utf8");

function wranglerTables(): Record<string, Record<string, string>> {
  const tables: Record<string, Record<string, string>> = { "": {} };
  let current = "";
  for (const raw of WRANGLER.split("\n")) {
    const line = raw.trim();
    const table = /^\[\[?([A-Za-z0-9_.-]+)\]\]?$/.exec(line);
    if (table !== null) {
      current = table[1]!;
      tables[current] ??= {};
      continue;
    }
    const pair = /^([A-Za-z_]+)\s*=\s*(.*)$/.exec(line);
    if (pair !== null) tables[current]![pair[1]!] = pair[2]!.replace(/^"(.*)"$/, "$1");
  }
  return tables;
}

test("TEST_APPROVAL_KEY is absent from the production block; only staging says STAGING = on", () => {
  const tables = wranglerTables();
  for (const [name, keys] of Object.entries(tables)) {
    assert.ok(!("TEST_APPROVAL_KEY" in keys), `TEST_APPROVAL_KEY is a secret, not a setting of [${name}]`);
  }
  assert.ok(!/^[^#\n]*TEST_APPROVAL_KEY\s*=/m.test(WRANGLER));
  assert.notEqual(tables.vars!.STAGING, "on");
  assert.equal(tables["env.staging.vars"]!.STAGING, "on");
  assert.equal(tables.vars!.DB_BACKEND, "supabase"); // production never runs the local database
});

test("the 5-minute cron runs in production and in staging; staging is a Worker of its own", () => {
  const tables = wranglerTables();
  assert.equal(tables.triggers!.crons, '["*/5 * * * *"]');
  assert.equal(tables["env.staging.triggers"]!.crons, '["*/5 * * * *"]');
  assert.equal(tables[""]!.name, "goalcup-ingest");
  assert.equal(tables["env.staging"]!.name, "goalcup-ingest-staging");
  assert.equal(tables[""]!.workers_dev, "false"); // production: custom domain only
  assert.equal(tables[""]!.routes, '[{ pattern = "ingest.agentcommunity.org", custom_domain = true }]');
  // wrangler DOES inherit `routes`: without this, a staging deploy moves the production custom domain
  // to the staging Worker (it happened once, 2026-10-15).
  assert.equal(tables["env.staging"]!.routes, "[]");
  assert.notEqual(tables.r2_buckets!.preview_bucket_name, tables.r2_buckets!.bucket_name); // dev never writes production
  // wrangler does not inherit vars into an environment: staging repeats every one, and has its own events and bucket.
  for (const name of Object.keys(tables.vars!)) assert.ok(name in tables["env.staging.vars"]!, `staging needs ${name}`);
  assert.notEqual(tables["env.staging.vars"]!.EVENT_ID, tables.vars!.EVENT_ID);
  assert.notEqual(tables["env.staging.vars"]!.PRACTICE_EVENT_ID, tables.vars!.PRACTICE_EVENT_ID);
  assert.notEqual(tables["env.staging.r2_buckets"]!.bucket_name, tables.r2_buckets!.bucket_name);
});

test("production and staging both bind the device limiter; staging's limits are low enough to see a 429", () => {
  const tables = wranglerTables();
  assert.equal(tables["durable_objects.bindings"]!.name, "DEVICE_LIMITER");
  assert.equal(tables["env.staging.durable_objects.bindings"]!.name, "DEVICE_LIMITER"); // not inherited by an environment
  assert.equal(tables.migrations!.new_sqlite_classes, '["DeviceLimiter"]');
  assert.ok(!/^\s*\[\[(env\.staging\.)?ratelimits\]\]/m.test(WRANGLER)); // the binding that never tripped is gone
  assert.ok(Number(tables.vars!.DEVICE_POLL_PER_MINUTE) >= 24); // one goalcup polls its code 12 times a minute
  assert.ok(Number(tables.vars!.DEVICE_START_PER_MINUTE) >= 120); // a venue or campus NAT starts many sign-ins
  assert.ok(Number(tables.vars!.DEVICE_TOKEN_PER_MINUTE) >= 1200); // per address: an abuse cap only
  assert.ok(Number(tables["env.staging.vars"]!.DEVICE_START_PER_MINUTE) <= 10);
  assert.ok(Number(tables["env.staging.vars"]!.DEVICE_POLL_PER_MINUTE) <= 10);
  assert.ok(!/^[^#\n]*RATE_LIMIT_KEY\s*=/m.test(WRANGLER)); // a secret, never a var
});

test("Workers Logs are on in production and in staging", () => {
  const tables = wranglerTables();
  assert.equal(tables.observability!.enabled, "true");
  assert.equal(tables["env.staging.observability"]!.enabled, "true"); // pinned here, not left to inheritance
});

test("Workers Logs keep the Worker's own console lines and no invocation logs, in production and in staging", () => {
  const tables = wranglerTables();
  assert.equal(tables["observability.logs"]!.invocation_logs, "false");
  assert.equal(tables["env.staging.observability.logs"]!.invocation_logs, "false"); // pinned here, not left to inheritance
});

test("production and staging carry the same non-empty minimum goalcup version", () => {
  const tables = wranglerTables();
  const floor = tables.vars!.MIN_COMPETITION_VERSION;
  assert.ok(floor !== undefined && /^\d+\.\d+\.\d+$/.test(floor), String(floor));
  assert.equal(tables["env.staging.vars"]!.MIN_COMPETITION_VERSION, floor); // not inherited by an environment
});

test("MIN_COMPETITION_VERSION refuses a 0.7 open in practice and test mode; continue is not refused", async () => {
  const p = inProcess("2026-11-06T09:00:00Z", { MIN_COMPETITION_VERSION: "1.0.0", TEST_EVENT_ID: "test" });
  try {
    for (const mode of ["practice", "test"] as const) {
      const token = await credentialFor(p.api, `m-${mode}`, mode); // a 1.0.0 sign-in
      const old = await p.api.call("POST", "/v1/runs", { token, json: openBody({ session_id: `s-${mode}`, proxy_version: "0.7.1" }) });
      assert.equal(old.status, 403, JSON.stringify(old.body));
      assert.equal(old.body.error, "forbidden");

      // A run opened by 1.0.0 continues from any version: a run already open finishes on what it began with.
      const opened = await p.api.call("POST", "/v1/runs", { token, json: openBody({ session_id: `s-${mode}` }) });
      assert.equal(opened.status, 201, JSON.stringify(opened.body));
      const { repo_url: _r, session_id: _s, proxy_version: _v, ...facts } = openBody();
      const cont = await p.api.call("POST", `/v1/runs/${opened.body.run_id}/continue`, {
        token,
        json: { ...facts, previous_entry_id: opened.body.entry_id, session_id: `c-${mode}`, proxy_version: "0.7.1" },
      });
      assert.equal(cont.status, 201, JSON.stringify(cont.body));
    }
  } finally {
    p.stop();
  }
});

test("an empty minimum is no limit", () => {
  assert.deepEqual(readConfig({ ...baseEnv, MIN_COMPETITION_VERSION: "" }).minCompetitionVersion, { kind: "none" });
  assert.deepEqual(readConfig({ ...baseEnv, MIN_COMPETITION_VERSION: "  " }).minCompetitionVersion, { kind: "none" });
  assert.deepEqual(readConfig(baseEnv).minCompetitionVersion, { kind: "none" });
  assert.deepEqual(readConfig({ ...baseEnv, MIN_COMPETITION_VERSION: "0.7.0" }).minCompetitionVersion, { kind: "set", v: [0, 7, 0] });
  assert.deepEqual(readConfig({ ...baseEnv, MIN_COMPETITION_VERSION: "1.12.3-rc.1" }).minCompetitionVersion, { kind: "set", v: [1, 12, 3] });
});

test("a malformed minimum is reported, not thrown", () => {
  for (const raw of ["0.7", "latest", "v1", "1.2", "x.y.z"]) {
    assert.deepEqual(readConfig({ ...baseEnv, MIN_COMPETITION_VERSION: raw }).minCompetitionVersion, { kind: "malformed", raw }, raw);
  }
});

test("the version rule: the first x.y.z, whatever follows is ignored, none is unknown", () => {
  assert.deepEqual(versionTriple("0.7.0"), [0, 7, 0]);
  assert.deepEqual(versionTriple("0.7.0-dev"), [0, 7, 0]);
  assert.deepEqual(versionTriple("goalcup v10.20.30+abc"), [10, 20, 30]);
  assert.deepEqual(versionTriple("1.2.3.4"), [1, 2, 3]);
  assert.deepEqual(versionTriple("1.2.3 then 4.5.6"), [1, 2, 3]);
  for (const bad of ["", "0.7", "latest", "1..2", "a.b.c", "99999999999999999999.1.1"]) assert.equal(versionTriple(bad), null, bad);
});

test("NEXT_EVENT_ID and NEXT_EVENT_FROM are set together or not at all", () => {
  assert.equal(readConfig(baseEnv).nextEvent, undefined);
  assert.equal(readConfig({ ...baseEnv, NEXT_EVENT_ID: "", NEXT_EVENT_FROM: "" }).nextEvent, undefined);
  assert.deepEqual(readConfig({ ...baseEnv, NEXT_EVENT_ID: "cup-2", NEXT_EVENT_FROM: "2027-01-22T00:00:00Z" }).nextEvent, {
    id: "cup-2",
    from: Date.parse("2027-01-22T00:00:00Z"),
  });
  const bad = (vars: Record<string, string>) =>
    assert.throws(() => readConfig({ ...baseEnv, ...vars }), (e) => e instanceof ApiError && e.code === "misconfigured", JSON.stringify(vars));
  bad({ NEXT_EVENT_ID: "cup-2" });
  bad({ NEXT_EVENT_FROM: "2027-01-22T00:00:00Z" });
  bad({ NEXT_EVENT_ID: "../x", NEXT_EVENT_FROM: "2027-01-22T00:00:00Z" });
  bad({ NEXT_EVENT_ID: "cup-2", NEXT_EVENT_FROM: "22 January 2027" });
});

test("from NEXT_EVENT_FROM on, a competition run opens in NEXT_EVENT_ID; practice and test runs stay where they are", async () => {
  const p = inProcess("2027-01-21T23:59:59Z", { EVENT_ID: "dry", NEXT_EVENT_ID: "cup-2", NEXT_EVENT_FROM: "2027-01-22T00:00:00Z", TEST_EVENT_ID: "test" });
  try {
    const eventOf = async (member: string, mode: "competition" | "practice" | "test") => {
      const token = await credentialFor(p.api, member, mode);
      const res = await p.api.call("POST", "/v1/runs", { token, json: openBody({ session_id: `s-${member}` }) });
      assert.equal(res.status, 201, JSON.stringify(res.body));
      return (await p.db().getRun(member, (res.body as { run_id: string }).run_id, null))!.run.event_id;
    };
    assert.equal(await eventOf("before", "competition"), "dry");
    p.after(1); // 00:00:00 on the day: the switch
    assert.equal(await eventOf("at", "competition"), "cup-2");
    assert.equal(await eventOf("at-practice", "practice"), "practice");
    assert.equal(await eventOf("at-test", "test"), "test");
    p.after(30 * 24 * 3600);
    assert.equal(await eventOf("later", "competition"), "cup-2");
  } finally {
    p.stop();
  }
});

test("EVENT_NOTE: empty or unset is none; a value goalcup could not print as a note stops every call", () => {
  assert.equal(readConfig(baseEnv).eventNote, undefined);
  assert.equal(readConfig(baseEnv).nextEventNote, undefined);
  assert.equal(readConfig({ ...baseEnv, NEXT_EVENT_NOTE: "Cup run." }).nextEventNote, "Cup run.");
  assert.throws(() => readConfig({ ...baseEnv, NEXT_EVENT_NOTE: "two\nlines" }), (e) => e instanceof ApiError && e.code === "misconfigured");
  assert.equal(readConfig({ ...baseEnv, EVENT_NOTE: "" }).eventNote, undefined);
  assert.equal(readConfig({ ...baseEnv, EVENT_NOTE: "Dry run." }).eventNote, "Dry run.");
  assert.equal(readConfig({ ...baseEnv, EVENT_NOTE: "x".repeat(NOTE_MAX_CHARS) }).eventNote, "x".repeat(NOTE_MAX_CHARS));
  for (const bad of ["x".repeat(NOTE_MAX_CHARS + 1), "\u001b[31mred", "a\u202Eb", "a\u200Bb", "two\nlines"]) {
    assert.throws(() => readConfig({ ...baseEnv, EVENT_NOTE: bad }), (e) => e instanceof ApiError && e.code === "misconfigured", JSON.stringify(bad));
  }
});

test("EVENT_NOTE comes first in the answers of a competition run in EVENT_ID, NEXT_EVENT_NOTE in those of one in NEXT_EVENT_ID, by the run's own event", async () => {
  const advisory = "Use the newer build.";
  const p = inProcess("2027-01-21T23:00:00Z", {
    EVENT_ID: "dry",
    NEXT_EVENT_ID: "cup-2",
    NEXT_EVENT_FROM: "2027-01-22T00:00:00Z",
    TEST_EVENT_ID: "test",
    EVENT_NOTE: "Dry run.",
    NEXT_EVENT_NOTE: "Cup run.",
    ADVISORIES_JSON: JSON.stringify(Array(NOTES_MAX).fill({ connector: "*", version: "*", os: "*", note: advisory })),
  });
  const { repo_url: _r, session_id: _s, ...facts } = openBody();
  const open = async (member: string, mode: "competition" | "practice" | "test") => {
    const token = await credentialFor(p.api, member, mode);
    const res = await p.api.call("POST", "/v1/runs", { token, json: openBody({ session_id: `s-${member}` }) });
    assert.equal(res.status, 201, JSON.stringify(res.body));
    return { token, run_id: res.body.run_id as string, entry_id: res.body.entry_id as string, notes: res.body.notes as string[] };
  };
  const cont = async (run: { token: string; run_id: string; entry_id: string }, session: string) => {
    const res = await p.api.call("POST", `/v1/runs/${run.run_id}/continue`, {
      token: run.token,
      json: { ...facts, previous_entry_id: run.entry_id, session_id: session },
    });
    assert.equal(res.status, 201, JSON.stringify(res.body));
    return res.body.notes as string[];
  };
  const withNote = ["Dry run.", ...Array(NOTES_MAX - 1).fill(advisory)];
  const without = Array(NOTES_MAX).fill(advisory);
  try {
    const dry = await open("dry", "competition");
    assert.deepEqual(dry.notes, withNote); // first, and the total stays at NOTES_MAX
    assert.deepEqual((await open("practice", "practice")).notes, without);
    assert.deepEqual((await open("test", "test")).notes, without);

    p.after(3600); // the switch: the dry run keeps its event, and its note
    assert.deepEqual(await cont(dry, "c-dry"), withNote);
    const cupNote = ["Cup run.", ...Array(NOTES_MAX - 1).fill(advisory)];
    const cup = await open("cup", "competition");
    assert.deepEqual(cup.notes, cupNote);
    assert.deepEqual(await cont(cup, "c-cup"), cupNote);
    assert.deepEqual((await open("practice-2", "practice")).notes, without);
  } finally {
    p.stop();
  }
});

test("without EVENT_NOTE a dry run's answers carry no notes of their own", async () => {
  const p = inProcess("2026-11-06T09:00:00Z", { EVENT_NOTE: "" });
  try {
    const token = await credentialFor(p.api, "m");
    const res = await p.api.call("POST", "/v1/runs", { token, json: openBody() });
    assert.equal(res.status, 201, JSON.stringify(res.body));
    assert.equal("notes" in res.body, false);
  } finally {
    p.stop();
  }
});

test("production switches to the cup event by itself, the moment the start window opens; staging never switches", () => {
  const tables = wranglerTables();
  const env = { ...baseEnv, ...tables.vars } as unknown as Env;
  assert.equal(tables.vars!.EVENT_ID, "goalcup-dryrun-2026");
  // RULES' timeline: the start window opens 23 January 2027, 00:00 UTC. The dry-run window closes at
  // that same moment, so a competition start works at every time before the start window closes.
  assert.deepEqual(readConfig(env).nextEvent, { id: "goalcup-cup-2026", from: Date.parse("2027-01-23T00:00:00Z") });
  assert.equal(tables["env.staging.vars"]!.NEXT_EVENT_ID, "");
  assert.equal(tables["env.staging.vars"]!.NEXT_EVENT_FROM, "");
});

test("both blocks tell a dry run's participant so, with a note goalcup can print", () => {
  const tables = wranglerTables();
  for (const block of ["vars", "env.staging.vars"]) {
    const vars = tables[block]!;
    assert.match(vars.EVENT_ID!, /dryrun/, block); // empty EVENT_NOTE before EVENT_ID ever names the cup event
    const env = { ...baseEnv, ...vars } as unknown as Env;
    assert.match(readConfig(env).eventNote ?? "", /^Dry run: this run does not count\./, block);
  }
  // The cup event's note only where there is a switch to it: production.
  assert.match(readConfig({ ...baseEnv, ...tables.vars } as unknown as Env).nextEventNote ?? "", /^Cup run: .* It counts\.$/);
  assert.equal(tables["env.staging.vars"]!.NEXT_EVENT_NOTE, "");
});
