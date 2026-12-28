# goalcup: open list

The open list for goalcup. Decisions live in [DECISIONS](docs/DECISIONS.md). Done is defined in
[AGENTS.md](AGENTS.md#done).

## Open owner questions

The twelve questions are in [PRD-00](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-00-index.md#owner-questions).
The build uses each default below until the owner answers.

1. Server and data. Default: no website database change; usage stats in R2, for organizers only.
2. Participant-facing changes. Default: yes to all five, including the whole environment for the
   harness minus proxy and CA variables; this touches D61's "forwards no key" clause.
3. Masking beyond option b. Default: no; only the run's `GH_TOKEN` is masked by exact value.
4. Rules and judging. Default: yes to all three; a tier does not decide eligibility.
5. Release order. Answered 26 Nov: the cup release is tagged from `main`, then `MIN_COMPETITION_VERSION` is raised to it and production deployed ([OPERATING](docs/OPERATING.md#dates-and-checklist)).
6. Run 1's prompt. Default: not committed; without the file, A1 runs the pad's `full` prompt.
7. Hermes and per-call matching. Closed 29 Nov: moot, no release copies `state.db`; Hermes's task logs give parentage only.
8. Short answers and the build budget. Default: the readings and report lines PRD-00 gives.
9. The watchdog's jobs. Default: the `start` or `continue` process, as PRD-00 lists.
10. Left guard class. Default: `[A-Za-z0-9_]`.
11. Rate-limit headers. Default: no exemption from the name rule.
12. One test-only build feature. Default: keep it, never in a release build.

- O1 ([ledger section 9](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md#9-open)), staging and the
  website database. Default: shared; no migrations, read-only use.
- O2, Copilot CLI and a subscription. Default: try the key; "not verified" if it fails.

## Still to decide

- Judging and result dates.
- Event capacity limits.
- Final judging rubric, shortlist threshold and appeal process.

## Known issues

- Platforms, and what has been tested on each: [README](README.md#platforms).
- Unmasked memory (held bytes, the run CA key) can still reach disk through swap on Linux
  ([PRD-00](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-00-index.md#architecture)).
- The `zstd` command line tool may stop short on a live entry; read one with `goalcup-verify dump`
  ([RECORD-FORMAT](docs/RECORD-FORMAT.md#compression-chunks-and-crash-recovery)).
- H-28: usage objects in the record carry plan, credit and billing data. They must be stripped
  before any research export, which comes after the event (D26); nothing does it yet.
- H-29: a key the model echoes split across stream pieces is written unmasked
  ([PRD-05](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-05-masking.md#risks-and-blind-spots)).
- F-07: a guarded key prefix right after a `-` inside a base64url run masks the rest of the run,
  failing closed past 16 KiB, until the first unit no live candidate reaches
  ([PRD-05](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-05-masking.md#risks-and-blind-spots), question 10).
- A private key block is masked for 15.5 KiB after its `BEGIN` line. The rest of a longer block (a
  PGP secret key with many signatures or a photo) is written raw
  ([SECURITY](SECURITY.md#what-a-check-does-not-prove)).
- The silence email says to do what the "Next line" of `goalcup status` says. Status has no line of
  that name: its `PROBLEM:` line names the command. The email text is in the database, so changing
  it is a migration ([NOTIFICATIONS](docs/NOTIFICATIONS.md)).
- `goalcup start` prints nothing while it asks GitHub. It makes three calls before the approval
  text (the token check, then two for the repository), each with 15 seconds to connect. Where
  GitHub does not answer at all, the terminal is silent for about 45 seconds.
- `goalcup start --name` has no length limit in the program: the website's form holds the rule.
  A name of some kilobytes makes an approval link too long to load, and the terminal prints no
  link without the name.
- `Fix::ctx` in `crates/goalcup/tests/cli_start.rs` points GitHub at `127.0.0.1:9` and assumes
  nothing listens there. On a machine with the discard service, every competition start test
  waits out the 30-second call timeout. `common::ports::refusing()` gives an address that refuses.

## Owner, before 23 Jan

- Production Worker deploy ([OPERATING](docs/OPERATING.md#deploy)), **before 22 January 2027, 00:00 UTC**.
  The Worker fixes merged after v1.2.0 (the cron, a GitHub `401`, the new log lines) are live only
  after it, and so are the switch to the cup event by itself, the switch time of D91, the dry-run
  and cup notes, and `GET /v1/connectors`. The website shows harness names from that route, and its
  dry-run row must move in the same days (D91): with only one of the two live, every competition
  start on 22 January is refused.
- `goalcup start --name` (pull request 452) is part of 1.2.1. Tag 1.2.1 only after the website's
  approval page accepts a link with `&name=`: open one on the live page with a signed-in account.
- The 1.2.1 release: the client changes merged after v1.2.0 reach participants only through it. `main`
  holds the version. Left, after the last merge under `crates/`: `sh scripts/gate.sh full` on that
  commit (its last pass was before pull request 452), the release rows on the Mac
  ([OPERATING](docs/OPERATING.md#release-rows-on-the-mac)), their pull request, then
  `sh scripts/release.sh tag 1.2.1` ([OPERATING](docs/OPERATING.md#releasing)). The tag is refused
  until those rows are on `main`. It is the first release with an attestation: check it
  ([packaging](packaging/README.md)).
- [RULES](docs/RULES.md#accounts-and-runs) says "After the window closes, an account can only
  `goalcup continue` its main run." It means competition runs: practice runs work after the
  window. Reword it or leave it.
- Canary on.
- Little Snitch back on, with one rule for `goalcup` to any server.
- In `server/worker/wrangler.toml` `[vars]`: raise `DEVICE_TOKEN_PER_MINUTE` and
  `DEVICE_START_PER_MINUTE` if the event needs more (1200 and 120 today). The switch to the cup
  event needs no hand: the Worker does it at `NEXT_EVENT_FROM`.

## After 1.0

- A one-hour run that passes (best so far misses on harness subagent counts, not loss).
- macOS CI job for the lifecycle tests (owner decision).
- A test run cut off on macOS can leave `goalcup recorder` orphans that keep respawning (found 4 Nov: 6 from a 3 Nov run, still alive); tests should end their process group, and check that the respawn cap (C.3) stops an orphan with no watchdog.
- Recorder failure domain: keep the relay alive across recorder restarts.
- Full proxy drain before the recorder exits.
- `run` and `ctl` leaf modules (arch-4).
- One include point for connector data (5 `include_str!` sites: both `model-hosts.toml`, both `shapes.tsv`, `tiers.toml`).
- Signed and notarized binaries (the release workflow attests build provenance).
- Windows (WSL2) tested.
- Multi-version matrix for Claude Code and Codex.
- A newcomer reads the docs through.
- Restated passwords stay raw (OpenClaw): server-side scrub.
- A local tool that cleans secrets off a participant's machine before the start (open contribution, RULES).
- Copilot and Droid subagent readers; Cline and Factory Droid rows.

## Left from the 1.0 plans

- The DECISIONS rewrite to 24 entries with a retired-numbers table (PRD-15). Each "This supersedes"
  line names every old entry its status rows point to (D3, D9, D37, D40, D43, D45, D46, D52, D53
  and D71 are not named today); D75, D76, D80, D81 and D84 go back to short prose.
- Hermes notes from D61 and D72 move into [its facts sheet](docs/harnesses/hermes-cli.md) (PRD-11).
- PRD-15's contributor run and organizer run.
- The judge view (PRD-08).
- PRD-14 G2 (sabotage) and G5 (the release workflow on three targets); PRD-12 P8 (contributor dry run).
- `stopped-runs.sql`, the organizer query for stopped runs (PRD-07).
- Following HTTP/2 PUSH_PROMISE, WebSocket over HTTP/2 (RFC 8441) (PRD-03); today each is a GAP
  (`h2_unsupported`), never silent. Compressed gRPC bodies are a GAP too (`unsupported_encoding`).
- The mask worker pool, only if PRD-02's throughput test shows masking is the slow stage (PRD-02).

## After the event

- One copy of the `shapes.tsv` parsing, in `crates/goalcup-format/src/shared.rs`.
- A seam S1-S18 table in [ARCHITECTURE](docs/ARCHITECTURE.md).
- Cut `scripts/check-links.py` to about 80 lines.
- Pad `version` and `release_versions` checked against the connector `checked` and `[[versions]]`.
- `goalcup setup`: a no undoes an earlier yes for a harness with a settings file.
- A part whose final heartbeat never landed in the wrap-up hour: its last line names `goalcup upload`.
- A chunk PUT that never connected leaves the cut as it is (it halves it today).
