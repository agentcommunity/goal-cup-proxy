// Per-request context: parsed configuration and the database.

import { CLOSE_AFTER_SECONDS, type Db } from "./db.ts";
import { LocalDb } from "./db-local.ts";
import { SupabaseDb } from "./db-supabase.ts";
import advisoriesFile from "./advisories.json" with { type: "json" };
import type { Env } from "./env.ts";
import { ApiError } from "./errors.ts";
import { type Advisory, noteProblem, validAdvisories } from "./notes.ts";
import { isTime, versionTriple } from "./util.ts";

export interface Config {
  /** The event of competition runs, and of practice runs. */
  eventId: string;
  /** From `from` (milliseconds) on, competition runs open in `id` instead (NEXT_EVENT_ID, NEXT_EVENT_FROM). */
  nextEvent: { id: string; from: number } | undefined;
  /** EVENT_NOTE: the first note of a competition run in `eventId`; undefined: none. */
  eventNote: string | undefined;
  /** NEXT_EVENT_NOTE: the same for a competition run in `nextEvent.id`; undefined: none. */
  nextEventNote: string | undefined;
  practiceEventId: string;
  /** The event of organizer test runs (TEST_EVENT_ID); undefined: no test runs here. */
  testEventId: string | undefined;
  /** deadline_at = official_start + this. RUN_HOURS * 3600, or RUN_SECONDS (local backend only). */
  runSeconds: number;
  /** The same for a practice run: PRACTICE_RUN_MINUTES * 60. */
  practiceRunSeconds: number;
  /** The compressed bytes a practice run may store: PRACTICE_MAX_BYTES (default 1 GiB). Other modes have no ceiling. */
  practiceMaxBytes: number;
  /** A run is closed this long after it ends. 24 h, or CLOSE_AFTER_SECONDS (local backend only). */
  closeAfterSeconds: number;
  /** The competition start window (local backend only); undefined: the database's, or always open. */
  startWindow: { opens: string | null; closes: string | null } | undefined;
  githubCheck: boolean;
  /** MIN_COMPETITION_VERSION. A malformed value is kept, not thrown: only competition starts refuse on it. */
  minCompetitionVersion: MinVersion;
  /** The rows the open and continue answers take their notes from: advisories.json, or ADVISORIES_JSON (local backend only). */
  advisories: readonly Advisory[];
}

export type MinVersion = { kind: "none" } | { kind: "set"; v: [number, number, number] } | { kind: "malformed"; raw: string };

/** MIN_COMPETITION_VERSION: empty or unset is no limit; a value without `x.y.z` is reported, never thrown. */
function minVersion(raw: string | undefined): MinVersion {
  if (raw === undefined || raw.trim() === "") return { kind: "none" };
  const v = versionTriple(raw);
  return v === null ? { kind: "malformed", raw } : { kind: "set", v };
}

export interface Ctx {
  env: Env;
  db: Db;
  cfg: Config;
  now: () => Date;
}

const misconfigured = (message: string) => new ApiError(500, "misconfigured", message);

function positiveNumber(name: string, raw: string | undefined, fallback: number, unit: string, max: number): number {
  if (raw === undefined || raw === "") return fallback;
  const n = Number(raw);
  if (!Number.isFinite(n) || n <= 0 || n > max) throw misconfigured(`${name} must be a positive number of ${unit}.`);
  return n;
}

/**
 * RUN_SECONDS, CLOSE_AFTER_SECONDS and the START_WINDOW_* edges exist so tests can run a whole
 * lifecycle in seconds. They are honoured only with DB_BACKEND=local; anywhere else their
 * presence is a mistake worth stopping for, not a value to ignore.
 */
function testOnly(env: Env, name: "RUN_SECONDS" | "CLOSE_AFTER_SECONDS" | "START_WINDOW_OPENS" | "START_WINDOW_CLOSES" | "ADVISORIES_JSON"): string | undefined {
  const raw = env[name];
  if (raw === undefined || raw === "") return undefined;
  if (env.DB_BACKEND !== "local") throw misconfigured(`${name} is for DB_BACKEND=local (tests) only.`);
  return raw;
}

const testOnlySeconds = (env: Env, name: "RUN_SECONDS" | "CLOSE_AFTER_SECONDS"): number | undefined => {
  const raw = testOnly(env, name);
  return raw === undefined ? undefined : positiveNumber(name, raw, 0, "seconds", 365 * 24 * 3600);
};

function testOnlyTime(env: Env, name: "START_WINDOW_OPENS" | "START_WINDOW_CLOSES"): string | null {
  const raw = testOnly(env, name);
  if (raw === undefined) return null;
  if (!isTime(raw)) throw misconfigured(`${name} must be an RFC 3339 time like 2026-11-06T09:00:00Z.`);
  return raw;
}

/** advisories.json; a file that fails its shape check (test/notes.test.ts pins it) gives no notes rather than odd ones. */
const ADVISORIES: readonly Advisory[] = validAdvisories(advisoriesFile) === null ? (advisoriesFile as Advisory[]) : [];

function advisories(env: Env): readonly Advisory[] {
  const raw = testOnly(env, "ADVISORIES_JSON");
  if (raw === undefined) return ADVISORIES;
  let rows: unknown;
  try {
    rows = JSON.parse(raw);
  } catch {
    throw misconfigured("ADVISORIES_JSON is not JSON.");
  }
  const problem = validAdvisories(rows);
  if (problem !== null) throw misconfigured(`ADVISORIES_JSON: ${problem}.`);
  return rows as Advisory[];
}

/**
 * TEST_APPROVAL_KEY switches on a route that approves a device request as any member, so it is
 * honoured only where that is meant: DB_BACKEND=local (tests, `wrangler dev`) or STAGING=on.
 * Anywhere else its presence is a mistake worth stopping every call for.
 */
function checkTestApprovalKey(env: Env): void {
  if (env.TEST_APPROVAL_KEY === undefined || env.TEST_APPROVAL_KEY === "") return;
  if (env.DB_BACKEND !== "local" && env.STAGING !== "on") {
    throw misconfigured("TEST_APPROVAL_KEY is for DB_BACKEND=local (tests) or STAGING=on only.");
  }
}

/** NEXT_EVENT_ID with NEXT_EVENT_FROM. One without the other, or a malformed one, stops every call: a wrong switch must show at the deploy, not on the day. */
function nextEvent(env: Env): Config["nextEvent"] {
  const id = env.NEXT_EVENT_ID ?? "";
  const from = env.NEXT_EVENT_FROM ?? "";
  if (id === "" && from === "") return undefined;
  if (!/^[a-z0-9][a-z0-9-]{0,63}$/.test(id) || !isTime(from) || Number.isNaN(Date.parse(from))) {
    throw misconfigured("NEXT_EVENT_ID and NEXT_EVENT_FROM are set together: an event id and an RFC 3339 time like 2026-11-06T09:00:00Z.");
  }
  return { id, from: Date.parse(from) };
}

/** EVENT_NOTE or NEXT_EVENT_NOTE: empty or unset is none; one goalcup could not print as a note stops every call. */
function eventNote(env: Env, name: "EVENT_NOTE" | "NEXT_EVENT_NOTE"): string | undefined {
  const raw = env[name] ?? "";
  if (raw === "") return undefined;
  const problem = noteProblem(raw);
  if (problem !== null) throw misconfigured(`${name}: ${problem}.`);
  return raw;
}

/** The event a competition run that starts at `now` belongs to. */
export function competitionEvent(cfg: Config, now: Date): string {
  return cfg.nextEvent !== undefined && now.getTime() >= cfg.nextEvent.from ? cfg.nextEvent.id : cfg.eventId;
}

export function readConfig(env: Env): Config {
  checkTestApprovalKey(env);
  // The event id becomes part of every R2 key, so it is restricted to a safe alphabet.
  if (typeof env.EVENT_ID !== "string" || !/^[a-z0-9][a-z0-9-]{0,63}$/.test(env.EVENT_ID)) {
    throw misconfigured("EVENT_ID must be lowercase letters, digits and dashes.");
  }
  if (typeof env.PRACTICE_EVENT_ID !== "string" || !/^[a-z0-9][a-z0-9-]{0,63}$/.test(env.PRACTICE_EVENT_ID)) {
    throw misconfigured("PRACTICE_EVENT_ID must be lowercase letters, digits and dashes.");
  }
  if (env.TEST_EVENT_ID !== undefined && !/^[a-z0-9][a-z0-9-]{0,63}$/.test(env.TEST_EVENT_ID)) {
    throw misconfigured("TEST_EVENT_ID must be lowercase letters, digits and dashes.");
  }
  const opens = testOnlyTime(env, "START_WINDOW_OPENS");
  const closes = testOnlyTime(env, "START_WINDOW_CLOSES");
  return {
    eventId: env.EVENT_ID,
    nextEvent: nextEvent(env),
    eventNote: eventNote(env, "EVENT_NOTE"),
    nextEventNote: eventNote(env, "NEXT_EVENT_NOTE"),
    practiceEventId: env.PRACTICE_EVENT_ID,
    testEventId: env.TEST_EVENT_ID === "" ? undefined : env.TEST_EVENT_ID,
    runSeconds: testOnlySeconds(env, "RUN_SECONDS") ?? positiveNumber("RUN_HOURS", env.RUN_HOURS, 168, "hours", 24 * 365) * 3600,
    practiceRunSeconds: positiveNumber("PRACTICE_RUN_MINUTES", env.PRACTICE_RUN_MINUTES, 10, "minutes", 24 * 60) * 60,
    practiceMaxBytes: positiveNumber("PRACTICE_MAX_BYTES", env.PRACTICE_MAX_BYTES, 1073741824, "bytes", 2 ** 40),
    closeAfterSeconds: testOnlySeconds(env, "CLOSE_AFTER_SECONDS") ?? CLOSE_AFTER_SECONDS,
    startWindow: opens === null && closes === null ? undefined : { opens, closes },
    githubCheck: env.GITHUB_CHECK === "on",
    minCompetitionVersion: minVersion(env.MIN_COMPETITION_VERSION),
    advisories: advisories(env),
  };
}

export async function getDb(env: Env): Promise<Db> {
  // Production is the default. `local` must be asked for by name.
  const backend = env.DB_BACKEND ?? "supabase";
  try {
    if (backend === "supabase") return new SupabaseDb(env.SUPABASE_URL, env.SUPABASE_KEY, env.STAGING === "on");
    if (backend === "local") {
      const cfg = readConfig(env);
      return LocalDb.create(env.TRACES, { closeAfterSeconds: cfg.closeAfterSeconds, startWindow: cfg.startWindow });
    }
  } catch (e) {
    // The detail goes to the Worker's log only: a caller without a credential gets this answer too,
    // and a configuration error must not echo configuration.
    console.error(`misconfigured: ${e instanceof Error ? e.message : String(e)}`);
    throw misconfigured("The database is not configured correctly; the Worker's log says how.");
  }
  console.error(`misconfigured: DB_BACKEND must be "supabase" or "local", not "${backend}"`);
  throw misconfigured("The database is not configured correctly; the Worker's log says how.");
}

export async function makeCtx(env: Env): Promise<Ctx> {
  const cfg = readConfig(env);
  const db = await getDb(env);
  return { env, db, cfg, now: () => new Date(Math.floor(Date.now() / 1000) * 1000) };
}
