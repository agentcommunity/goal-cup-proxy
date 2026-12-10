// The device-flow rate limits (src/ratelimit.ts) against the real DeviceLimiter class behind a fake
// Durable Object namespace: starts per address, polls per device code with a per-address cap, the
// IPv6 /64 key, the keyed hash, the missing-binding and missing-key refusals, the health check, and
// the per-member limits on starts that ask GitHub and on heartbeats.

import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { test } from "node:test";
import type { Env } from "../src/env.ts";
import { ApiError } from "../src/errors.ts";
import worker from "../src/index.ts";
import { DeviceLimiter, clientAddress, limitAddress, limitDeviceCode } from "../src/ratelimit.ts";
import { deviceBody } from "./helpers/client.ts";
import { WINDOW, lifecycle } from "./helpers/rig.ts";

const RATE_LIMIT_KEY = "test-rate-limit-key-".padEnd(48, "x");

/** A namespace that keeps one DeviceLimiter per name, as Cloudflare does, and records the names. */
function fakeNamespace() {
  const objects = new Map<string, DeviceLimiter>();
  const names: string[] = [];
  const ns = {
    idFromName: (name: string) => {
      names.push(name);
      return name;
    },
    get: (id: string) => {
      if (!objects.has(id)) objects.set(id, new DeviceLimiter());
      const obj = objects.get(id)!;
      return { fetch: (url: string, init: RequestInit) => obj.fetch(new Request(url, init)) };
    },
  };
  return { names, objects, binding: ns as unknown as DurableObjectNamespace };
}

const req = (ip: string | null) => new Request("https://x/v1/device", { method: "POST", headers: ip === null ? {} : { "cf-connecting-ip": ip } });
const limited = (e: unknown) => e instanceof ApiError && e.status === 429 && e.code === "rate_limited" && Number(e.headers["retry-after"]) >= 1 && Number(e.headers["retry-after"]) <= 60;
const code = (n: number) => n.toString(16).padStart(64, "0");

/** Run `fn` with console.error captured; returns what was logged. */
async function quietly(fn: () => Promise<unknown>): Promise<string[]> {
  const logged: string[] = [];
  const real = console.error;
  console.error = (...args: unknown[]) => void logged.push(args.map(String).join(" "));
  try {
    await fn();
  } finally {
    console.error = real;
  }
  return logged;
}

test("over the start limit is 429 rate_limited with Retry-After; addresses and calls count apart", async () => {
  const f = fakeNamespace();
  const env = { DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY, DEVICE_START_PER_MINUTE: "2" } as unknown as Env;
  await limitAddress(env, req("203.0.113.5"), "start");
  await limitAddress(env, req("203.0.113.5"), "start");
  await assert.rejects(limitAddress(env, req("203.0.113.5"), "start"), limited);
  await limitAddress(env, req("203.0.113.6"), "start"); // another address has its own count
  await limitAddress(env, req("203.0.113.5"), "token"); // and so has the other call
});

test("a key is an HMAC under RATE_LIMIT_KEY: no raw address, and not the plain SHA-256 an attacker could enumerate", async () => {
  const f = fakeNamespace();
  await limitAddress({ DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY } as unknown as Env, req("203.0.113.5"), "start");
  const expected = createHmac("sha256", RATE_LIMIT_KEY).update("start\u0000" + "203.0.113.5").digest("hex").slice(0, 32);
  assert.deepEqual(f.names, [`start:${expected}`]);
  const other = fakeNamespace();
  await limitAddress({ DEVICE_LIMITER: other.binding, RATE_LIMIT_KEY: RATE_LIMIT_KEY.replace("x", "y") } as unknown as Env, req("203.0.113.5"), "start");
  assert.notEqual(other.names[0], f.names[0]); // another secret, another key
});

test("polls count per device code: many codes behind one address each keep their own limit", async () => {
  const f = fakeNamespace();
  const env = { DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY } as unknown as Env; // the production defaults
  // 50 participants behind one NAT, each polling every 5 seconds for a minute: 600 polls, no 429.
  for (let poll = 0; poll < 12; poll++) {
    for (let p = 0; p < 50; p++) {
      await limitAddress(env, req("198.51.100.1"), "token");
      await limitDeviceCode(env, code(p));
    }
  }
  // One code polled far faster than goalcup does is refused, and only that code.
  for (let i = 12; i < 30; i++) await limitDeviceCode(env, code(0));
  await assert.rejects(limitDeviceCode(env, code(0)), limited);
  await limitDeviceCode(env, code(99));
});

test("the per-address poll cap still stops a flood of codes from one address", async () => {
  const f = fakeNamespace();
  const env = { DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY, DEVICE_TOKEN_PER_MINUTE: "3" } as unknown as Env;
  for (let i = 0; i < 3; i++) await limitAddress(env, req("198.51.100.1"), "token");
  await assert.rejects(limitAddress(env, req("198.51.100.1"), "token"), limited);
});

test("an IPv6 client is counted by its /64", async () => {
  assert.equal(clientAddress("2001:db8:aa:bb:1:2:3:4"), "2001:db8:aa:bb::/64");
  assert.equal(clientAddress("2001:DB8:AA:BB::99"), "2001:db8:aa:bb::/64");
  assert.equal(clientAddress("2001:db8::1"), "2001:db8:0:0::/64");
  assert.equal(clientAddress("2001:0db8:00aa:00bb:ffff:ffff:ffff:ffff"), "2001:db8:aa:bb::/64");
  assert.equal(clientAddress("::ffff:192.0.2.1"), "192.0.2.1");
  assert.equal(clientAddress("192.0.2.1"), "192.0.2.1");
  assert.equal(clientAddress(null), "unknown");

  const f = fakeNamespace();
  const env = { DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY, DEVICE_START_PER_MINUTE: "1" } as unknown as Env;
  await limitAddress(env, req("2001:db8:aa:bb::1"), "start");
  await assert.rejects(limitAddress(env, req("2001:db8:aa:bb:ffff::2"), "start"), limited); // same /64: same count
  await limitAddress(env, req("2001:db8:aa:bc::1"), "start"); // the next /64 is another client
});

test("no limiter on the local backend means no limit", async () => {
  await limitAddress({ DB_BACKEND: "local" } as unknown as Env, req("203.0.113.5"), "start");
  await limitDeviceCode({ DB_BACKEND: "local" } as unknown as Env, code(1));
});

test("no limiter on the Supabase backend refuses the call with 500 misconfigured and says why in the log", async () => {
  const logged = await quietly(async () => {
    for (const env of [{}, { DB_BACKEND: "supabase" }]) {
      await assert.rejects(limitAddress(env as unknown as Env, req("203.0.113.5"), "start"), (e) => e instanceof ApiError && e.status === 500 && e.code === "misconfigured");
    }
    // Through the Worker too: a deployed Worker without the binding never runs the device flow unlimited.
    const env = { DB_BACKEND: "supabase", SUPABASE_URL: "https://example.supabase.co", SUPABASE_KEY: "sb_secret_k", EVENT_ID: "cup", PRACTICE_EVENT_ID: "practice", TRACES: {} } as unknown as Env;
    for (const path of ["/v1/device", "/v1/device/token"]) {
      const res = await worker.fetch(new Request(`https://x${path}`, { method: "POST", headers: { "cf-connecting-ip": "198.51.100.7", "content-type": "application/json" }, body: "{}" }), env);
      assert.equal(res.status, 500);
      assert.equal(((await res.json()) as { error: string }).error, "misconfigured");
    }
  });
  assert.ok(logged.some((l) => /DEVICE_LIMITER/.test(l)));
});

test("a bound limiter without RATE_LIMIT_KEY (or with a short one) is misconfigured, and the log says so without the key", async () => {
  const f = fakeNamespace();
  const logged = await quietly(async () => {
    for (const key of [undefined, "short"]) {
      await assert.rejects(limitAddress({ DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY: key } as unknown as Env, req("203.0.113.5"), "start"), (e) => e instanceof ApiError && e.status === 500 && e.code === "misconfigured");
    }
  });
  assert.ok(logged.some((l) => /RATE_LIMIT_KEY/.test(l)));
  assert.ok(!logged.some((l) => l.includes("short")));
  assert.equal(f.names.length, 0); // nothing counted under an unkeyed name
});

test("a limit that is not a positive integer is misconfigured", async () => {
  const f = fakeNamespace();
  await quietly(() =>
    assert.rejects(limitDeviceCode({ DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY, DEVICE_POLL_PER_MINUTE: "lots" } as unknown as Env, code(1)), (e) => e instanceof ApiError && e.code === "misconfigured"),
  );
});

test("POST /v1/device answers 429 before any database call when the limit is spent", async () => {
  const f = fakeNamespace();
  const env = { DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY, DEVICE_START_PER_MINUTE: "1", DB_BACKEND: "local", EVENT_ID: "cup", PRACTICE_EVENT_ID: "practice", TRACES: {} } as unknown as Env;
  const call = () => worker.fetch(new Request("https://x/v1/device", { method: "POST", headers: { "cf-connecting-ip": "198.51.100.7", "content-type": "application/json" }, body: "{}" }), env);
  assert.equal((await call()).status, 400); // under the limit: the body is checked (and is malformed)
  const res = await call();
  assert.equal(res.status, 429);
  assert.deepEqual(await res.json(), { error: "rate_limited", message: "Too many requests from this address; wait a minute and try again." });
});

test("POST /v1/device/token is limited per device code before the database is asked", async () => {
  const f = fakeNamespace();
  const env = { DEVICE_LIMITER: f.binding, RATE_LIMIT_KEY, DEVICE_POLL_PER_MINUTE: "2", DB_BACKEND: "local", EVENT_ID: "cup", PRACTICE_EVENT_ID: "practice", TRACES: {} } as unknown as Env;
  let dbCalls = 0;
  (env as unknown as { TRACES: unknown }).TRACES = {
    get: async () => (dbCalls++, null),
    put: async () => null,
    list: async () => ({ objects: [], truncated: false }),
    head: async () => null,
  };
  const poll = (c: string) => worker.fetch(new Request("https://x/v1/device/token", { method: "POST", headers: { "cf-connecting-ip": "198.51.100.7", "content-type": "application/json" }, body: JSON.stringify({ device_code: c }) }), env);
  assert.notEqual((await poll(code(1))).status, 429);
  assert.notEqual((await poll(code(1))).status, 429);
  const before = dbCalls;
  const res = await poll(code(1));
  assert.equal(res.status, 429);
  assert.equal(((await res.json()) as { message: string }).message, "This sign-in is polled too often; wait a minute and try again.");
  assert.equal(dbCalls, before); // refused before any database read
  assert.notEqual((await poll(code(2))).status, 429); // the same address, another code: not limited
});

test("GET /v1/health answers ok without configuration", async () => {
  const res = await worker.fetch(new Request("https://x/v1/health"), {} as Env);
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { status: "ok" });
});

/** A 429 rate_limited reply, as the in-process client returns it. */
const refused = (r: { status: number; body: { error?: string }; headers: Headers }) =>
  r.status === 429 && r.body.error === "rate_limited" && Number(r.headers.get("retry-after")) >= 1 && Number(r.headers.get("retry-after")) <= 60;

lifecycle("starts that ask GitHub are limited per account, before GitHub is asked; a practice start is not", async (r) => {
  Object.assign(r.env, { DEVICE_LIMITER: fakeNamespace().binding });
  let asked = 0;
  const realFetch = globalThis.fetch;
  globalThis.fetch = (async () => (asked++, new Response("{}", { status: 404 }))) as typeof fetch;
  try {
    const alice = await r.cred("alice");
    for (let i = 0; i < 6; i++) assert.equal((await r.open(alice, "s1")).status, 400); // no such repository
    const seventh = await r.open(alice, "s1");
    assert.ok(refused(seventh), JSON.stringify(seventh.body));
    assert.equal(asked, 6, "the refused start never asked GitHub");
    assert.equal((await r.open(await r.cred("bob"), "b1")).status, 400);
    assert.equal((await r.open(await r.cred("alice", "practice"), "p1")).status, 201);
    r.after(60);
    assert.equal((await r.open(alice, "s1")).status, 400);
  } finally {
    globalThis.fetch = realFetch;
  }
}, { ...WINDOW, GITHUB_CHECK: "on" });

lifecycle("heartbeats are limited per account over all its runs: the 61st in a minute is 429 and stores nothing", async (r) => {
  Object.assign(r.env, { DEVICE_LIMITER: fakeNamespace().binding });
  const [main, practice, bob] = [await r.cred("alice"), await r.cred("alice", "practice"), await r.cred("bob")];
  const a = await r.start(main, "s1");
  const p = await r.start(practice, "p1");
  const b = await r.start(bob, "b1");
  for (let i = 0; i < 40; i++) assert.equal((await r.beat(main, a.run_id, a.entry_id)).status, 200);
  for (let i = 0; i < 20; i++) assert.equal((await r.beat(practice, p.run_id, p.entry_id)).status, 200);
  const over = await r.beat(main, a.run_id, a.entry_id);
  assert.ok(refused(over), JSON.stringify(over.body));
  assert.equal((r.storedRun(a.run_id).entries as { heartbeat_count: number }[])[0]!.heartbeat_count, 40, "refused before the database");
  assert.equal((await r.beat(bob, b.run_id, b.entry_id)).status, 200);
  r.after(60);
  assert.equal((await r.beat(main, a.run_id, a.entry_id)).status, 200);
});

lifecycle("a limiter that fails lets an authenticated heartbeat through and logs; the harness is never blocked", async (r) => {
  const working = fakeNamespace().binding;
  let down = false;
  const flaky = {
    idFromName: (n: string) => working.idFromName(n),
    get: (id: never) => (down ? { fetch: async () => { throw new Error("limiter down"); } } : working.get(id)),
  };
  Object.assign(r.env, { DEVICE_LIMITER: flaky as unknown as DurableObjectNamespace });
  const main = await r.cred("alice");
  const a = await r.start(main, "s1");
  down = true; // the device sign-in above is limited by address; the heartbeat is the call under test
  let res: Awaited<ReturnType<typeof r.beat>> | undefined;
  const logged = await quietly(async () => {
    res = await r.beat(main, a.run_id, a.entry_id);
  });
  assert.equal(res!.status, 200);
  assert.ok(logged.some((l) => /limiter/.test(l)), logged.join("\n"));
});

lifecycle("a limiter that throws lets a device start through", async (r) => {
  const down = { idFromName: (n: string) => n, get: () => ({ fetch: async () => { throw new Error("limiter down"); } }) };
  Object.assign(r.env, { DEVICE_LIMITER: down as unknown as DurableObjectNamespace });
  let res: Awaited<ReturnType<typeof r.api.call>> | undefined;
  const logged = await quietly(async () => {
    res = await r.api.call("POST", "/v1/device", { json: deviceBody() });
  });
  assert.equal(res!.status, 200, JSON.stringify(res!.body));
  assert.ok(logged.some((l) => /limiter/.test(l)), logged.join("\n"));
});

lifecycle("a limiter that answers 500 lets a device poll through to the database", async (r) => {
  const down = { idFromName: (n: string) => n, get: () => ({ fetch: async () => new Response("boom", { status: 500 }) }) };
  Object.assign(r.env, { DEVICE_LIMITER: down as unknown as DurableObjectNamespace });
  let res: Awaited<ReturnType<typeof r.api.call>> | undefined;
  await quietly(async () => {
    res = await r.api.call("POST", "/v1/device/token", { json: { device_code: code(1) } });
  });
  assert.equal(res!.status, 410, JSON.stringify(res!.body)); // a code never issued: the database answered
});

lifecycle("an honest member's worst minute (3 practice runs and a competition run, final heartbeats backing off) is never refused", async (r) => {
  Object.assign(r.env, { DEVICE_LIMITER: fakeNamespace().binding });
  const entries = [];
  for (const [mode, session] of [["competition", "c1"], ["practice", "p1"], ["practice", "p2"], ["practice", "p3"]] as const) {
    const token = await r.cred("alice", mode);
    entries.push({ token, run: await r.start(token, session) });
  }
  // Each entry: its 5-minute beat, a beat on a change of recording state, then the final heartbeat
  // and its backoff repeats (2, 4, 8, 16 and 30 s): 7 beats, 28 in the minute.
  let sent = 0;
  for (const { token, run } of entries) {
    for (const final of [false, false, true, true, true, true, true]) {
      const res = await r.beat(token, run.run_id, run.entry_id, { final });
      assert.equal(res.status, 200, JSON.stringify(res.body));
      sent++;
    }
  }
  assert.equal(sent, 28);
});
