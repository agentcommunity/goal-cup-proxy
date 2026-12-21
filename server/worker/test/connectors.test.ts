// GET /v1/connectors (src/connectors.json): the file matches the connectors folder, every row meets
// the contract in docs/UPLOAD-API.md, and the route serves it without configuration.

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import connectors from "../src/connectors.json" with { type: "json" };
import type { Env } from "../src/env.ts";
import worker from "../src/index.ts";

// The rule of crates/goalcup-format/build.rs: every connectors/*.toml but hidden files and the two list files.
const SKIP = new Set(["model-hosts.toml", "tiers.toml"]);

test("connectors.json is the connectors folder", () => {
  const dir = join(import.meta.dirname, "../../../connectors");
  const want = readdirSync(dir)
    .filter((f) => f.endsWith(".toml") && !f.startsWith(".") && !SKIP.has(f))
    .map((f) => {
      const text = readFileSync(join(dir, f), "utf8");
      const field = (key: string) => {
        const value = new RegExp(`^${key} = "([^"]+)"$`, "m").exec(text)?.[1];
        assert.ok(value, `connectors/${f}: no line ${key} = "..." (one space each side of =, no trailing comment)`);
        return value;
      };
      return { id: field("id"), name: field("name") };
    })
    .sort((a, b) => (a.id < b.id ? -1 : 1));
  assert.deepEqual(connectors, want, `Paste this into server/worker/src/connectors.json:\n${JSON.stringify(want, null, 2)}`);
});

test("every id and name meets the contract", () => {
  assert.ok(connectors.length <= 100);
  for (const c of connectors) {
    assert.match(c.id, /^[a-z0-9][a-z0-9-]{0,39}$/);
    assert.match(c.name, /^[A-Za-z0-9][A-Za-z0-9 .+-]{0,39}$/);
  }
});

test("GET /v1/connectors serves the list, in maintenance mode too", async () => {
  for (const env of [{}, { MAINTENANCE: "on" }]) {
    const res = await worker.fetch(new Request("https://x/v1/connectors"), env as Env);
    assert.equal(res.status, 200);
    assert.equal(res.headers.get("cache-control"), "public, max-age=300");
    assert.deepEqual(await res.json(), { connectors });
  }
});

test("POST /v1/connectors is refused with 405 and allow: GET", async () => {
  const res = await worker.fetch(new Request("https://x/v1/connectors", { method: "POST" }), {} as Env);
  assert.equal(res.status, 405);
  assert.equal(res.headers.get("allow"), "GET");
  assert.equal(((await res.json()) as { error: string }).error, "method_not_allowed");
});
