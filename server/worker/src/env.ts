// The Worker's bindings, variables and secrets. See README.md for what each one is.

export interface Env {
  /** R2 bucket: raw chunks under traces/…; the cron's health marker at cron/health.json (src/notices.ts); (local backend only) state under state/…. */
  TRACES: R2Bucket;

  /** Event that new competition runs belong to, e.g. "cup". */
  EVENT_ID: string;
  /**
   * The event that new competition runs belong to from NEXT_EVENT_FROM (RFC 3339) on, in place of
   * EVENT_ID. Both set or both empty: the switch to the cup event needs no deploy on the day.
   */
  NEXT_EVENT_ID?: string;
  NEXT_EVENT_FROM?: string;
  /**
   * A note (as in src/notes.ts) sent first in the open and continue answers of every competition run
   * whose event is EVENT_ID; never for NEXT_EVENT_ID, practice or test. Empty or unset: none.
   */
  EVENT_NOTE?: string;
  NEXT_EVENT_NOTE?: string;
  /** Event that practice runs belong to, e.g. "practice". */
  PRACTICE_EVENT_ID: string;
  /** Event that organizer test runs belong to (mode `test`); unset: this server opens no test run. */
  TEST_EVENT_ID?: string;
  /** Run length in hours (default 168). */
  RUN_HOURS?: string;
  /** Practice run length in minutes (default 10). */
  PRACTICE_RUN_MINUTES?: string;
  /** Compressed bytes a practice run may store (default 1 GiB); competition and test runs have no ceiling. */
  PRACTICE_MAX_BYTES?: string;
  /**
   * Tests only, DB_BACKEND=local only: run length in seconds; seconds after a run ends until it is
   * closed (default 24 h); and the competition start window (RFC 3339, `2026-11-06T09:00:00Z`;
   * an unset edge is open). In production the window is the event's row in the database.
   */
  RUN_SECONDS?: string;
  CLOSE_AFTER_SECONDS?: string;
  START_WINDOW_OPENS?: string;
  START_WINDOW_CLOSES?: string;
  /** Tests only, DB_BACKEND=local only: the advisories rows as JSON, in place of src/advisories.json. */
  ADVISORIES_JSON?: string;

  /** "supabase" (default) or "local" (wrangler dev and tests only). */
  DB_BACKEND?: string;

  /**
   * The oldest goalcup (`x.y.z`, as in the version rule: the first three numbers) that may start a
   * competition run or ask for a competition sign-in. Empty or unset: no minimum. Anything else
   * that is not `x.y.z` makes those two calls answer 500 misconfigured and nothing else.
   */
  MIN_COMPETITION_VERSION?: string;

  /** Where the member approves a device request: the website's page, without a query string. */
  APPROVAL_URL?: string;
  /**
   * Secret, tests only: switches on `POST /v1/device/approve`, which approves a device request as
   * any member. Honoured only with DB_BACKEND=local or STAGING=on; set anywhere else, every call
   * answers 500 misconfigured. Leave it unset in production.
   */
  TEST_APPROVAL_KEY?: string;
  /** "on" marks a staging deployment: every database call says so (x-goalcup-deployment), and it is the only non-local place TEST_APPROVAL_KEY may be set. */
  STAGING?: string;

  /**
   * Durable Object namespace (class DeviceLimiter) that rate-limits POST /v1/device and
   * /v1/device/token per client address or device code, and per member the starts that ask GitHub
   * and the heartbeats (src/ratelimit.ts). Unbound: no limit with DB_BACKEND=local; those calls
   * answer 500 misconfigured on the Supabase backend.
   */
  DEVICE_LIMITER?: DurableObjectNamespace;
  /**
   * Calls a minute: starts per client address (default 120), polls per device code (default 30),
   * and polls per client address, an abuse cap only (default 1200).
   */
  DEVICE_START_PER_MINUTE?: string;
  DEVICE_POLL_PER_MINUTE?: string;
  DEVICE_TOKEN_PER_MINUTE?: string;
  /**
   * Secret, at least 32 characters: the HMAC key of every rate-limit key. Required with
   * DEVICE_LIMITER (500 misconfigured without it), except with DB_BACKEND=local.
   */
  RATE_LIMIT_KEY?: string;

  /** "on" answers every call 503 + Retry-After. */
  MAINTENANCE?: string;
  MAINTENANCE_RETRY_AFTER?: string;

  /** "on" checks with the GitHub API that repo_url is public. Anything else: no check. */
  GITHUB_CHECK?: string;
  GITHUB_TOKEN?: string;

  /** Secrets for the Supabase backend. */
  SUPABASE_URL?: string;
  SUPABASE_KEY?: string;
}
