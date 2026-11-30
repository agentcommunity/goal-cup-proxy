// PUT /v1/runs/{id}/chunks/{offset}: store bytes of the chain. docs/UPLOAD-API.md has the contract
// (section "PUT /v1/runs/{run_id}/chunks/{offset}"); the steps below follow its order.
//
//   1. refuse early, before the body is read (offset, size, headers, the run and entry)
//   2. a retry of a chunk already stored: answer from the stored chunk, body unread (before the
//      run state is looked at, so a retry is answered whatever has happened since)
//   3. the run state: open, the entry not sealed, and nothing past the end of the run
//   4. offset / prev / first_seq must continue exactly where the entry stands (409 otherwise)
//   5. stream the body into R2, create-only, with R2 checking the sha256 (422 if wrong); a practice
//      run stops at PRACTICE_MAX_BYTES (410); other runs have no size limit, a run that crosses
//      each 10 GiB writes one log line instead
//   6. one atomic database step advances offset/head, records the chunk, and adds the chunk's
//      compressed size to the entry's stored_bytes and one to its chunk_count
//   7. answer with the new position {offset, next_seq, head, received_at, sealed}; if this chunk
//      ends at the end the final heartbeat committed, the server now holds the whole chain and
//      seals the entry (runs.ts trySeal)

import type { Ctx } from "./context.ts";
import { type ChunkRecord, type EntryRow, type RunRow, isPastEnd } from "./db.ts";
import { ApiError, closed, conflict, json, malformed, notFound, tooLarge } from "./errors.ts";
import { FINAL_RETRY_AFTER, requireOpen, requireRun, trySeal } from "./runs.ts";
import { formatTime, isEntryId, isHex64, parseSafeUint } from "./util.ts";

export const MAX_CHUNK_BYTES = 33_554_432; // 32 MiB, compressed

interface ChunkHeaders {
  entryId: string;
  length: number; // uncompressed bytes the chunk holds
  sha256: string; // of the request body
  firstSeq: number;
  lastSeq: number;
  prev: string;
  head: string;
}

export async function putChunk(ctx: Ctx, member: string, runId: string, offsetText: string, request: Request): Promise<Response> {
  // 1. Everything that needs no database and no body.
  const offset = parseSafeUint(offsetText);
  if (offset === null) throw malformed("The offset in the path must be a non-negative whole number.");
  const contentLength = checkContentLength(request);
  const h = parseHeaders(request);

  // 1. ...and the run and entry: this member's, and the entry one of the run's segments.
  const { run, entry } = await requireRun(ctx, member, runId, h.entryId);

  // 2. A chunk the server already holds, sent again (a reply was lost): same offset and the same
  //    headers -> the same answer as the first time, without touching the body, and `sealed` as the entry stands.
  const held = offset < entry.offset ? await ctx.db.getChunk(member, runId, entry.entry_id, offset) : null;
  if (held !== null && sameChunk(held, h)) return storedAnswer(held, entry.sealed_at !== null);

  // 3. The run state: open (not closed), the entry not sealed, and a practice run under its ceiling.
  requireOpen(ctx, run, entry);
  if (run.mode === "practice" && run.stored_bytes + contentLength > ctx.cfg.practiceMaxBytes) {
    throw closed("This practice run has reached its upload limit.");
  }

  // 3. ...and the end. Once the run is over a chunk is accepted only after the final heartbeat has
  //    committed where the entry's chain ends (until then: wait, 503). Once an end is committed,
  //    whether or not the run is over, nothing may go beyond it (410).
  if (entry.final === null && isPastEnd(run, ctx.now())) {
    throw new ApiError(503, "awaiting_final", "The run is over: send the final heartbeat, then upload the rest.", {
      "retry-after": String(FINAL_RETRY_AFTER),
    });
  }
  if (entry.final !== null && goesBeyond(h, entry.final)) {
    throw closed("This chunk goes past the end of the entry that the final heartbeat committed.");
  }
  if (offset < entry.offset) {
    throw conflict(`The server already holds bytes up to offset ${entry.offset} and nothing like this chunk at ${offset}.`);
  }

  // 4. Continue exactly where the server is.
  if (offset !== entry.offset) throw conflict(`This chunk starts at ${offset} but the server expects offset ${entry.offset}.`);
  if (h.prev !== entry.head) throw conflict("Goalcup-Prev is not the head the server holds.");
  if (h.firstSeq !== entry.next_seq) throw conflict(`Goalcup-First-Seq is ${h.firstSeq} but the server expects ${entry.next_seq}.`);

  // 5. Stream into R2.
  const key = chunkKey(run, entry, offset, h.sha256);
  await storeBody(ctx, request, contentLength, key, h.sha256);

  // 6. One atomic step that records everything; 7. the answer.
  const receivedAt = formatTime(ctx.now());
  const chunk: ChunkRecord = {
    entry_id: entry.entry_id,
    offset,
    length: h.length,
    sha256: h.sha256,
    first_seq: h.firstSeq,
    last_seq: h.lastSeq,
    prev: h.prev,
    head: h.head,
    r2_key: key,
    received_at: receivedAt,
  };
  const result = await ctx.db.commitChunk({ member_id: member, run_id: runId, chunk, stored_bytes: contentLength });
  switch (result) {
    case "committed":
      noteLargeRun(run, contentLength);
      return storedAnswer(chunk, await sealIfComplete(ctx, member, runId, entry, h));
    case "conflict": {
      // Someone moved the run between our check and our commit. If that someone was a retry of
      // this very chunk, answer as for that retry; otherwise goalcup must re-read the position.
      const stored = await ctx.db.getChunk(member, runId, entry.entry_id, offset);
      if (stored !== null && sameChunk(stored, h)) return storedAnswer(stored, await sealIfComplete(ctx, member, runId, entry, h));
      throw conflict("The run moved while this chunk was being stored; read the position again.");
    }
    case "beyond_final":
      throw closed("This chunk goes past the end of the entry that the final heartbeat committed.");
    case "closed":
      throw closed("This run is no longer open.");
    case "not_found":
      throw notFound("That entry does not belong to this run.");
  }
}

/** The stored chunk is the one these headers describe: a retry of it, not another chunk at its offset. */
function sameChunk(c: ChunkRecord, h: ChunkHeaders): boolean {
  return c.length === h.length && c.head === h.head && c.sha256 === h.sha256 && c.prev === h.prev && c.first_seq === h.firstSeq && c.last_seq === h.lastSeq;
}

const LOG_EVERY_BYTES = 10 * 1024 ** 3; // 10 GiB

/** One log line each time a committed chunk takes the run across another 10 GiB, so the owner sees a large run. */
function noteLargeRun(run: RunRow, contentLength: number): void {
  const before = run.stored_bytes;
  const after = before + contentLength;
  if (Math.floor(after / LOG_EVERY_BYTES) > Math.floor(before / LOG_EVERY_BYTES)) console.warn(`large-run ${run.run_id} stored=${after}`);
}

/**
 * After a commit: if the final heartbeat had committed an end and this chunk ends exactly there, the
 * server holds the whole chain, so it seals the entry. Only the committed final head is ever passed.
 */
async function sealIfComplete(ctx: Ctx, member: string, runId: string, entry: EntryRow, h: ChunkHeaders): Promise<boolean> {
  if (entry.final === null || h.lastSeq !== entry.final.seq || h.head !== entry.final.head) return false;
  return trySeal(ctx, member, runId, entry.entry_id, entry.final.head);
}

/** Past the committed end: it ends after the final seq, or ends at it with another head. */
function goesBeyond(h: ChunkHeaders, final: { seq: number; head: string }): boolean {
  return h.lastSeq > final.seq || (h.lastSeq === final.seq && h.head !== final.head);
}

function storedAnswer(c: ChunkRecord, sealed: boolean): Response {
  return json(200, { offset: c.offset + c.length, next_seq: c.last_seq + 1, head: c.head, received_at: c.received_at, sealed });
}

/** traces/{event}/{run_id}/{entry_id}/{offset:016}-{sha256}.zst. The hash is in the name, so a name is only ever those bytes. */
function chunkKey(run: RunRow, entry: EntryRow, offset: number, sha256: string): string {
  return `traces/${run.event_id}/${run.run_id}/${entry.entry_id}/${String(offset).padStart(16, "0")}-${sha256}.zst`;
}

function checkContentLength(request: Request): number {
  const raw = request.headers.get("content-length");
  if (raw === null) throw malformed("Content-Length is required.");
  const n = parseSafeUint(raw);
  if (n === null) throw malformed("Content-Length is not a number.");
  if (n > MAX_CHUNK_BYTES) throw tooLarge(`A chunk is at most ${MAX_CHUNK_BYTES} bytes compressed.`);
  if (n === 0) throw malformed("The body is empty.");
  if (request.body === null) throw malformed("The body is missing.");
  return n;
}

function parseHeaders(request: Request): ChunkHeaders {
  const get = (name: string): string => {
    const v = request.headers.get(name);
    if (v === null) throw malformed(`The ${name} header is required.`);
    return v;
  };
  const type = (request.headers.get("content-type") ?? "").split(";")[0]!.trim().toLowerCase();
  if (type !== "application/zstd") throw malformed("Content-Type must be application/zstd.");

  const entryId = get("Goalcup-Entry-Id");
  if (!isEntryId(entryId)) throw malformed("Goalcup-Entry-Id must be e and 16 lowercase hex digits.");
  const length = parseSafeUint(get("Goalcup-Length"));
  if (length === null || length === 0) throw malformed("Goalcup-Length must be a positive whole number.");
  const sha256 = get("Goalcup-Sha256");
  if (!isHex64(sha256)) throw malformed("Goalcup-Sha256 must be 64 lowercase hex digits.");
  const firstSeq = parseSafeUint(get("Goalcup-First-Seq"));
  const lastSeq = parseSafeUint(get("Goalcup-Last-Seq"));
  if (firstSeq === null || lastSeq === null) throw malformed("Goalcup-First-Seq and Goalcup-Last-Seq must be whole numbers.");
  if (lastSeq < firstSeq) throw malformed("Goalcup-Last-Seq is before Goalcup-First-Seq.");
  const prev = get("Goalcup-Prev");
  const head = get("Goalcup-Head");
  if (!isHex64(prev) || !isHex64(head)) throw malformed("Goalcup-Prev and Goalcup-Head must be 64 lowercase hex digits.");
  return { entryId, length, sha256, firstSeq, lastSeq, prev, head };
}

/**
 * Stream the request body into R2 without holding it in memory. R2 hashes what it receives and
 * refuses the object if the hash is not `sha256` (nothing is stored; 422). The put is
 * create-only: if the key exists it holds bytes that earlier passed this same hash check (the hash
 * is in the key), e.g. a previous attempt stored them but its database step failed. R2 answers that
 * put with null, or under the bucket lock with an error (10069); either way the object there is kept
 * and the commit goes on.
 */
async function storeBody(ctx: Ctx, request: Request, contentLength: number, key: string, sha256: string): Promise<void> {
  // FixedLengthStream gives R2 the length up front and fails the upload if the body is a byte
  // longer or shorter than Content-Length said.
  const { readable, writable } = new FixedLengthStream(contentLength);
  // Not awaited: if R2 finishes without reading (key exists), waiting here would never end.
  // An error in the pipe also fails the put, which is where it is handled.
  request.body!.pipeTo(writable).catch(() => {});
  try {
    await ctx.env.TRACES.put(key, readable, {
      sha256,
      httpMetadata: { contentType: "application/zstd" },
      onlyIf: { etagDoesNotMatch: "*" },
    });
  } catch (e) {
    const text = String(e);
    // A checksum failure is recognised by its text (R2 error code 10037, "The SHA-256 checksum you
    // specified did not match"), proven against real R2 on staging on 26 Oct 2026 (README, "Before
    // launch"). Anything not recognised is logged under its own name, so a later R2 wording change
    // shows up as 502s with this line.
    if (/10037|checksum|did not match/i.test(text)) {
      console.warn(`r2-put-digest-mismatch ${key}: ${text}`);
      throw new ApiError(422, "digest_mismatch", "The body's SHA-256 is not Goalcup-Sha256. Nothing was stored.");
    }
    // Under the bucket lock R2 refuses an existing key with an error (10069), not null. The key names
    // the SHA-256 R2 checked when it first stored the object, so an object there holds these bytes.
    const stored = await ctx.env.TRACES.head(key).catch((h: unknown) => {
      console.error(`r2-head-failed ${key}: ${String(h)}`);
      return null;
    });
    if (stored !== null) {
      console.warn(`r2-put-already-stored ${key}: ${text}`);
      return;
    }
    console.error(`r2-put-unrecognised-error ${key}: ${text}`);
    throw new ApiError(502, "upstream_error", "Storage could not keep the chunk right now.");
  }
}
