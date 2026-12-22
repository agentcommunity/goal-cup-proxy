# Decisions

Current rules and historical decisions. Code and docs cite them as `D<number>`. A number never
changes and is never reused. Add or change an entry only when a rule changes. Entries for rules
that no code or doc cites any more are removed; git history keeps them. An entry marked
superseded or retired is retained to explain history and references; follow the named replacement.

Entries are short on purpose. The code and its tests are the detail. D1 to D26 are older decisions
retained for references; some have been superseded or retired.

From goalcup 1.0, read [Owner decisions in force](#owner-decisions-in-force) and D75 to D91
first; they replace the clauses the status table names.

## Owner decisions in force

The owner's decisions for goalcup 1.0. Each points to the entry that carries it.

**29 Oct 2026**, after phase 2 ([progress notes](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-29-record-everything-progress.md#owner-decisions-after-phase-2-29-oct)):

- Less code is better. Cut first ([VISION](../VISION.md)).
- Record everything, and never block the harness (D78).
- No caps of our own (D79).
- A full disk gets no special handling (D78).
- A session file's path is its ID, and session files are not compared byte for byte with the disk (D76).
- Masking option b (D80).

**29 Oct 2026, night** ([the ledger](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md)):

- goalcup 1.0: a fresh core, the old crates deleted, no backward compatibility (D84).
- One process (D75).
- The GCR1 record format (D76).
- Written counts (D77).
- One system for every harness, gateways included (D81).
- Tiers come from the test pad (D82).
- Usage stats are worked out after upload (D83).

**PRD-00 owner questions** ([the list](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-00-index.md#owner-questions)).

- goalcup ends the harness only at the deadline, on `goalcup seal` and on the server's `stop`,
  with no termination proof (D85) (default, PRD-00 question 2).
- `goalcup setup` always writes the auto-update switch, and writes the no-prompt values after one
  question (D86) (default, PRD-00 question 2).
- `goalcup login` is cut, and file connectors load in practice and test runs only (D84) (default,
  PRD-00 questions 2 and 4).
- A tier says how well goalcup records a harness, not whether a run is eligible (D82) (default,
  PRD-00 question 4).
- No exact-value masking beyond the run's `GH_TOKEN`, and no wider Stripe rule (D80) (default,
  PRD-00 question 3).
- The watchdog is the `start` or `continue` process, and its only recording job is the restart
  (D75) (default, PRD-00 question 9).
- The left guard class is a letter, a digit or `_` (D80) (default, PRD-00 question 10).
- One test-only build feature stays, never in a release build (D84) (default, PRD-00 question 12).

**4 Nov 2026**, owner (commit `35e2f2d7`):

- Company networks are not supported: no proxy chaining, no added trust roots (D87).

**10 Dec 2026**, owner:

- The switch to the cup event is scheduled, not done by hand (D89).
- The start window does not move (D90).

**19 Dec 2026**, owner:

- The dry run ends when the start window opens (D91).

The open list is in [TODO](../TODO.md).

## Status

Where each entry stands on 30 Oct 2026. "Current" means follow it as written. "Partly superseded"
means some clauses are replaced; the entry names which. Read the replacing entry for those clauses.
Update this table in the same PR as any entry it lists.

| D | Status | Replaced by |
|---|---|---|
| D1 | partly superseded | D81 (the "hosts the connector declares" clause: one host list for every harness); the no-base-URL rule stands |
| D2 | partly superseded | D76 (session files are not compared byte for byte with the disk) |
| D3 | partly superseded | D75 (the daemon is now the recorder inside the one goalcup process; record raw, interpret later stands), D84 (signing) |
| D4 | partly superseded | D75 (the run-scoped daemon, its start on `control.json`, the registry lock race and the residual held in a daemon's memory: one goalcup process records each entry); the one-workspace, one-entry paragraph stands, with `goalcup continue` closing a dead entry before the next part takes over the workspace |
| D5 | current | |
| D7 | superseded | D37, D57 |
| D9 | partly superseded | D78 (every loss is a gap with a start, an end, a reason and the lost bytes when known), D76 (a gap is a GCR1 record, not a chained one) |
| D10 | current | |
| D11 | current | D11's clone case is D56 |
| D12 | superseded | D53 (itself superseded by D76) |
| D14 | partly superseded | D80 (the masking rules; the evidence is a MASK record); D14's rule detail is D36 |
| D16 | partly superseded | D84 (the signed receipt is removed) |
| D22 | partly superseded | D85 (when and how goalcup ends the harness; no termination proof) |
| D23 | retired | `connectors/` and RULES |
| D24 | superseded | D84 (the control API is removed) |
| D25 | partly superseded | D66 (the agent may ask for the time left) |
| D26 | partly superseded | D83 (usage stats are read after upload by `goalcup-verify usage`) |
| D30 | superseded | D84 (no termination proof) |
| D36 | partly superseded | D80 (the masking rules), D84 (decoders: only the model and usage parts stay) |
| D37 | partly superseded | D75 (clause 5, the loopback ingest), D76 (the v5 `LocalFinish` paragraph), D78 (clause 3, disk capacity before launch) |
| D38 | partly superseded | D52 (the cheapest-model clause), D69 and D71 (the agent's git login) |
| D39 | partly superseded | D57 (chat mode; the headless launch clause is removed) |
| D40 | partly superseded | D61 (the Hermes clause), D56 (the 180 s budget), D75 (producers and the drain share), D78 (the disk reservation), D85 (the termination bound) |
| D41 | partly superseded | D43 (CA rule), D52 (model clause), D61 (seed and key scan), D80 (the key-fragment rule) |
| D42 | partly superseded | D84 (the v5 freeze: no backward compatibility before Edition 01) |
| D43 | partly superseded | D61 (ruling 2); ruling 3 amended by WP12; ruling 4 withdrawn by D70; D84 (the pin tests of ruling 5, `goalcup doctor` in ruling 7), D76 (the v5 fields of ruling 6) |
| D44 | current | |
| D45 | superseded | D76 (no reader for v5 traces, so no v5 integrity exit) |
| D46 | superseded | D75 (no separate daemon), D84 (no pins) |
| D47, D48 | current | |
| D49 | superseded | D60, D61 |
| D50 | superseded | D61 |
| D51 | partly superseded | D84 (pins: connectors are compiled in), D81 (the shared provider host table is the one host list) |
| D52 | partly superseded | D76 (the v5 `Launch` fields) |
| D53 | superseded | D76 |
| D54 | superseded | D76 |
| D55 | superseded | D76 |
| D56 | partly superseded | D71 (a clone is decided at finish; the workspace admission rule), D75 (the daemon's drain share) |
| D57 | partly superseded | D79 (the `max_files` cap and its gap), D75 (the create request to the daemon) |
| D58 | superseded | D75 |
| D59 | current | |
| D60 | partly superseded | D80 (a masked byte is `*`, same length, with a MASK record, not `<redacted:run_secret>`), D75 (the hand-off to the daemon) |
| D61 | partly superseded | D62 (model traffic for listed providers only), D71 (the home's `.env` is not hashed), D72 (Hermes 0.22: a trust entry for the model URL; the session file is optional), D74 (the token sentence), and in part PRD-00 question 2 as a default until the owner answers (the harness gets the participant's whole environment minus proxy and CA variables, which touches the forwards-no-key clause) |
| D62 | partly superseded | D74 (a missing value may fall back to the connector's hosts; `env` is no longer a deny word; one indirection through `via`), D81 (one host list for every harness) |
| D63 | superseded | D84 (signing and receipts are removed) |
| D64 | partly superseded | D78 (its disk-watch clause, changed by D65 before: a full disk gets no special handling), D76 (its backoff clause) |
| D65 | superseded | D78 |
| D66 | partly superseded | D84 (the `goalcup mcp` tool is removed); pull-only `goalcup time-left` and the seal refusal (D85) stand |
| D67 | superseded | D86 (default, PRD-00 question 2) |
| D68 | superseded | D84 (the connector contract freeze is removed) |
| D69 | partly superseded | D71 (the clone, the practice folder, the five login variables and the push check are gone; no keys held, the four-step setup and no GitHub in setup stand), D84 (`goalcup login` in setup), and in part PRD-00 question 2 (the harness gets the participant's whole environment, which replaces the environment clause) |
| D70 | partly superseded | D84 (pins and `--dev` are removed; the Worker refuses clients below `MIN_COMPETITION_VERSION` in every mode), D88 (the run guard) |
| D71 | partly superseded | D84 (the `--dev` clause; the 0.6.1 clause that keeps the hidden `goalcup git-credential` and the `github.json` loader; the clause that reads and ignores an old `prep.json` holding `work_root`), D75 (the daemon restart in the run secrets clause), D76 (the v5 `seal.json` field) |
| D72 | partly superseded | D73 (`goalcup continue` resumes Hermes once model calls are recorded; setup removes the stale CA file) |
| D73 | partly superseded | D75, D84 (the sentence on the daemon and the control API) |
| D74 | partly superseded | D81 (the host rule and the tunnel list), D79 (the tunnel list's row cap) |
| D75 to D88 | current | |
| D89 | partly superseded | D91 (the switch time) |
| D90 | partly superseded | D91 (the dry-run row's close) |
| D91 | current | |

## D1. No API proxy. The harness's own transcript is the evidence.

Goal Cup Proxy never sets or changes a harness's model base URL, in any harness or milestone.
Subscription auth would break, and the harness must talk to its real provider.

A **process-scoped forward proxy** is allowed. It listens on loopback and is reached only through
the harness process's own `HTTPS_PROXY`. It is trusted only through a CA named in that process's
environment. It decrypts only the provider hosts the connector declares and tunnels every other
host. Credentials are stripped before anything is hashed, stored or uploaded (D36). The code that
enforces the no-base-URL rule is `capture_policy.rs`; tests cite D1 for it.

## D2. Two legs per harness: native and wire.

The native leg is the harness's own session files. The wire leg is the recorded model traffic.
Neither leg erases a gap in the other. The older hook leg is gone (D48).

## D3. Record raw, interpret later.

The daemon captures, redacts, hashes and uploads. It parses and judges nothing. Every judgement is
made in the verifier, which is open source and re-runnable. The verifier is its own binary
(`goalcup-verify`); there is no `goalcup verify`. The daemon never links the verifier. This keeps
the signed, hard-to-change daemon small.

## D4. One daemon at a time, run-scoped. No service.

`goalcup start` and `goalcup seal` start `goalcup-daemon --exit-when-idle` when none answers on
`control.json`. It runs detached with an environment built from nothing and exits once no capture
is unfinished. The registry's redb lock decides a start race. Crash recovery is `goalcup seal`
starting a daemon that reopens the entry for status and seal only.

One workspace holds one entry. The exception: a continued run's next segment takes over the
workspace of its last entry once that entry is sealed or the daemon could not reopen it. An entry
whose seal write failed keeps the workspace. Residual: the set of entries that failed to reopen
lives only in that daemon's memory, so a later daemon may reopen the old entry beside the new one.
It is recovered (status and seal only) and routes nothing.

## D5. The agent must never see its own evidence.

Capture is scoped to folders Goal Cup Proxy created. `artifact_root` (the traces) and
`workspace_parent` may not contain each other, so an agent that lists its workspace's parent never
sees the run's evidence. `config.rs` checks this twice: on the spelled paths and on the resolved ones.

## D7. Start flow.

Superseded by D37 and D57. `goalcup start` creates the empty workspace and launches the harness
fresh. The participant types the first prompt in chat mode. The headless launch and its
`--goal-file` flag are removed.

## D9. Gap policy.

Loss is stated, never hidden. A gap is a chained record with a reason. A trace with a gap is
incomplete and never clean. Goal Cup Proxy's job is to keep recording and to say what it lost.

## D10. One harness per entry.

Subagents of the same harness are allowed. Running another harness as a subagent is not: the event
compares harnesses. The rule is checked by reviewing the recorded traffic. Goal Cup Proxy never stops a
second harness and never reads one as an error. A provider hostname or a missing decoder alone does
not prove a second harness: record the unknown identity and say it is unknown. A home-made loop
(`homemade`) built on an SDK that runs Claude Code or Codex underneath is one harness, the loop
(owner, 27 Nov 2026; RULES Harness support).

## D11. The seal records the workspace.

The seal manifest (`seal.json`, digest bound into the chain) lists the workspace at the end. For a
clone of the participant's repository it records a commit and an uncommitted digest instead (D56).

## D12. Versions.

Superseded by D53. Goal Cup Proxy records the harness build that ran and refuses none.

## D14. Redaction happens at capture.

Redaction runs before bytes are hashed or reach disk. Each `Segment` carries redaction evidence
beside the redacted bytes. See D36 for the current two-tier rule.

## D16. The server fixes the clock.

The server's signed start receipt gives `started_at` and `deadline_at`. The chain's seq-0
`Baseline` is the head the receipt signs. There is no separate arming signal: launch plus the first
chained record is the start.

## D22. Kill the process tree, not the launcher.

A connector declares how its harness is ended: `process_group` or `native_pid` (the npm wrapper of
Codex hides the native binary), plus a grace. Seal-time termination follows it. See D30 and
[TERMINATION](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/archive/TERMINATION.md).

## D23. Harness tiers.

Retired. Which harnesses a build ships is in `connectors/` and in [RULES](RULES.md).

## D24. The control API is authenticated.

Every mutating route needs the daemon's bearer, kept in `control.json` at mode 0600. A hook
receiver no longer exists. The bearer is readable by the participant's own processes, including
the agent: that is inside the stated boundary ([SECURITY](../SECURITY.md)).

## D25. Status is for humans, never agent context.

Feedback on the run's state goes to the participant through `goalcup status` and the signed status
document. Nothing is injected into the agent.

*Narrowed by D66: the agent may ask `goalcup time-left`; nothing is pushed to it.*

## D26. Token usage is derived by the verifier, not enforced.

The verifier may sum usage counts. No rule sets a token budget. Plan, credit and billing fields
must be stripped before anything is published (open: [TODO](../TODO.md#known-issues), H-28).

## D30. `Confirmed` termination is bounded to the owned process set.

`Confirmed` means: a process-table sweep after signalling found no member of the owned set alive,
confirmed by a second sweep. The owned set is the root and what the daemon could reach by walking
its descendants. A process that left the walk before the first snapshot is outside it. The limit is
stated, not hidden. Full contract and per-platform windows: [TERMINATION](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/archive/TERMINATION.md).

## D36. Two-tier redaction on the wire leg, and a harness-agnostic recorder.

1. The harness's credential is never stored. The recording proxy strips credential headers by name and never
   decrypts sign-in or token-refresh hosts.
2. Body content is redacted best effort, locally, before disk. A participant's own file contents
   and tool results go to a private trace. Raw traces are never published.
3. Decoded is raw. Transport compression is undone on the tee, and the decoded body is what is
   redacted, hashed and stored. A body that cannot be decoded is stored as it arrived and gapped.
4. The recorder is harness-agnostic. The recording proxy does transport work only: terminate declared hosts,
   undo encodings, strip credentials. It never parses a message format. Decoders live in the
   verifier and are per provider protocol, not per harness. A missing decoder does not stop capture.

## D37. Autonomous runs, research evidence and open contributions.

1. The experiment is an agent working without human help. Goal Cup Proxy never supplies continuation,
   encouragement or input. A harness's own autonomous continuation is allowed when set before
   launch and recorded. Human help ends the unassisted interval; capture continues, labelled.
2. Research traces are a primary output. Local capture does transport, scoping, privacy,
   persistence and health. Semantic interpretation runs later in versioned decoders.
3. Real recorder disk capacity is required before launch, not a free-space check (see D40).
4. New harnesses are repeatable contributions: a capture profile (data) and, separately, a
   decoder. A missing decoder never prevents capture.
5. Loopback ingest is unauthenticated toward the receiver beyond a per-entry secret. A single-user
   host is assumed. A second local user is outside the threat model.

A distinct v5 `LocalFinish` binds the seal and the typed process outcome, so a local-only run
does not fake a signed deadline. A torn final line is kept and is never repaired or promoted.

## D38. **(M2)** Fresh per-run HOME for Claude Code; cheapest models for live tests.

Claude Code runs with a fresh per-run `HOME` whose only entry is a link to the user's
`Library/Keychains` (subscription login) and `CLAUDE_CONFIG_DIR` pointing at the isolated config
home. This is the only recipe measured with zero app-wide writes. The agent does not see the
user's dotfiles; add a scoped identity on purpose if a workload needs git or ssh. The
cheapest-model clause is superseded by D52.

## D39. **(M2)** Headless capture launches, ported extra redaction patterns, shared isolated Codex home.

- A connector's `[redaction].extra_patterns` apply on the capture path, with the same fail-closed
  bounded hold as the built-in rules.
- `capture.args` is the full launch template; the goal is one trailing argument. It is checked
  against capture-specific deny rules (D51).
- Codex uses one shared isolated `CODEX_HOME` per connector, never a per-entry copy. Runs on it
  are serialized by a lock, particularly for token refresh.
- The shared home keeps its exact leaf alias in the daemon request, the record and the child
  environment. The CLI checks and rechecks the alias and target identity, owner and `0700` mode
  before create. The daemon refuses every loaded connector's `real_dirs`. ACLs and a same-UID
  replacement after the last check are stated residuals.

## D40. **(M2)** Finish keeps the termination grace; the spawn window is closed; reservation release waits; Hermes uses DeepSeek.

- **Termination bound.** Finish keeps SIGTERM, the connector's grace, then SIGKILL. The capture
  budget never cuts the grace short. Inside the capture budget a drain share and a named commit
  reserve are split, so a producer that never settles still seals with a gap. The budget is 180 s
  (D56); the reserve is 2 s. The daemon terminates under the entry's run lock before draining
  ingest or stopping the native owner, keeping both capture legs live during termination.
  Both capture budget boundaries move by actual termination time. This amends C6's former
  drain-first order: a manual seal must let the launcher observe harness exit and close its
  proxy producer, rather than spend the drain share waiting on a producer whose harness is live.
  Stalled producers still expire with explicit loss; D22 and D30's authority limits are unchanged.
- **Spawn gate.** A capture launch must not leave a live harness that Goal Cup Proxy never durably
  recorded. The child waits before `exec` until the daemon has registered it.
- **Disk reservation.** One 3 GiB reserve file for each run (`RUN_RESERVE_BYTES`), held by the run host, reused all week
  and released after the last upload. A chain is quota-only (`CHAIN_QUOTA_BYTES`, 1 TiB logical).
  It preallocates nothing, so no grow-then-shrink release exists to fail.
- **Hermes** uses its `deepseek` provider with `DEEPSEEK_API_KEY` passed to the child only. No
  DeepSeek base URL is set.

*Superseded in part by D61: no key is passed, and Hermes uses the provider the participant set up
in its home.*

## D41. **(M2)** Hermes reference row: model, CA trust, key-fingerprint and key-fragment rules.

- **CA trust.** `HERMES_CA_BUNDLE` replaces Hermes's roots with the recording proxy's CA. That fails
  closed: Hermes trusts only the recording proxy, and the recording proxy verifies the real upstream. `SSL_CERT_FILE`
  stays refused. D43 generalises this to any connector.
- **Key fingerprint.** The private `auth.json` is pre-seeded so that Hermes never seeds its
  credential pool from the env key or writes `secret_fingerprint`.
- **Key fragments.** Before any Hermes run artifact is kept, a scan with the in-memory key (never
  stored) looks for its prefix (`key[:8]`), suffix (`key[-8:]`) and masked forms. A hit fails the
  row and the run folder stays local. Masked-key forms are also redacted on the wire (`masked_key`,
  a soft rule that only adds redaction).
- **Isolation.** Every Hermes call, version probes included, uses a private `HOME` and
  `HERMES_HOME`. The model clause is superseded by D52.

*Superseded in part by D61: Hermes's home is the participant's own and is not seeded, and
Goal Cup Proxy holds no key, so no run is scanned for one. The `masked_key` rule stays.*

## D42. Open source: data-only harnesses, open harness PRs.

A harness is data: a connector manifest under a `schema_version`. Common cases need no Rust edit.
A genuinely new capability (a new native-store form, a new credential) is a separate reviewed core
PR. Anyone may send a harness PR; connectors are trusted code, so a code owner reviews each one.
The public repository is `agentcommunity/goal-cup-proxy` (named `goal-cup-tracer` until October
2026; GitHub redirects the old URL), Apache-2.0, copyright AgentCommunity.
The protocol freezes at v5 for v0.x. macOS is the measured platform, Linux next, Windows later.

## D43. Harness contract v1: owner rulings, and D41's CA rule generalised.

The contract is `connectors/<id>/harness.toml`, schema 1.

1. One file per connector. No claim fields (`family`, `tier`, `tested_version_range`) exist.
2. Credentials are a closed list (`CREDENTIAL_ENV`): `DEEPSEEK_API_KEY`, `AMP_API_KEY` (D49). A
   credential needs a per-run config home and either `stderr_line` + `deferred` or
   `stdout_json` + `at_launch` identity (D50). `preassigned` and `none` stay refused.
   *Superseded in part by D61: the list is gone, and `[capture.credential]` is refused.*
3. *(Amended by WP12.)* A CA variable's name is connector data, held to a closed shape: a name
   ending `_CA_CERTIFICATE`, `_CA_CERTIFICATES`, `_CA_CERT`, `_CA_CERTS`, `_CA_BUNDLE` or
   `_CA_FILE`, under the shared env-name rules, or one of the two shared rows `SSL_CERT_FILE` and
   `REQUESTS_CA_BUNDLE`. A harness's own variable is handed the recording proxy CA alone, in either mode;
   a replace-mode one means the harness trusts only the recording proxy, which fails closed (D41). The
   shared rows are read by every tool child, so they are handed the system's roots plus the recording proxy
   CA, built for each run from the OS trust store, and take `mode = "extend"` only. That gives up
   failing closed for that harness (CHEAT-CHECKLIST), so a connector names a shared row only when
   the harness has no CA variable of its own. `SSL_CERT_DIR`, `CURL_CA_BUNDLE` and
   `NODE_TLS_REJECT_UNAUTHORIZED` stay refused. A new mode, shared row or name shape is a
   DECISIONS entry. This narrows D41's 'SSL_CERT_FILE stays refused' to connectors that have a CA
   variable of their own; D41's proxy-only trust for a replace-mode variable is unchanged.
4. The server keeps acceptable connector directory digests as data. The compiled pins in
   `pins/connector-dirs.txt` stay the local gate. A harness PR has no `.rs` file (D51).
   *Withdrawn by D70: the release is the list and the server keeps no digests. The rest of this
   ruling stands.*
5. Stranger harness PRs are accepted once the conformance and pin tests run in CI, the
   code-execution guards are validation rules, and the reviewer checklist covers the rest.
6. `Launch.run_public_key` and `Launch.connector_dir_sha256` are optional, skip-if-none fields in
   v5. The v5 freeze covers records, not the producer-to-daemon `FrameEvent`, which
   `CONTROL_API_VERSION` governs. A verifier change that makes a valid v5 trace invalid needs a
   DECISIONS entry (the reader corpus guards this).
7. An unknown `protocol_hint` is capture-only: `goalcup doctor` names it, and nothing is refused.
   A native store names its hint `protocol_hint`, like a host. A declared hint is a lowercase
   letter first, then `[a-z0-9.-]`, at most 64 bytes. The recorded field has no grammar and the
   reader may never tighten it.

## D44. OpenCode's native leg is a read-only snapshot of its own session's rows.

When OpenCode is added, the recorder opens its shared SQLite file read-only after the run and
records only the run's own session rows. That is a new native-store form and so a separate core PR
(D43). Rows edited in place during the run are not witnessed.

## D45. The integrity exit judges the record, not the run.

`goalcup-verify --capture-integrity` asks whether the record can be trusted. A stream that ends
`Interrupted` or `DecodeError`, a stream no decoder accepts, and a termination recorded
`Unresolved` do not lower exit 0. They appear in the research detail. Independent loss still
lowers it. Whether any of this counts against a participant is a scoring rule for the server, not
an integrity verdict. The v5 reader corpus pins this.

## D46. Capture creation binds both local halves to identical connector bytes.

`connector_dir_sha256` is required on the create request. The CLI sends the digest of the one
connector load that also gives its launch profile. The daemon loads and pin-checks its own copy and
compares before it allocates anything. A mismatch is the path-free `preflight_failed` refusal.

## D47. No DCO sign-off.

Contributions are accepted under Apache-2.0 section 5. The person who opens a PR says they read the
whole diff and discloses AI assistance. Code-owner review on `main` stays. A `Signed-off-by` line
is allowed and not checked.

## D48. The V1 path leaves the tree.

The V1 transcript-and-hook product path, its `v1-compat` feature, its upload, receipt and sign-in
code, `goalcup-devserver` and the V1 `manifest.toml` are deleted. Git history keeps them. The
daemon refuses a registry whose V1 row still owes work. The daemon config first kept parsing
`upload_url`, `server_public_key` and `receipt_binding`, and they drove nothing. Those keys and
the V1 cadence keys were deleted before release, and `DaemonConfig` refuses them as unknown fields.

## D49. **(M2)** Admit `AMP_API_KEY` as a child credential. *(Superseded by D61/D60.)*

`AMP_API_KEY` joins `CREDENTIAL_ENV`. It goes to the harness child only, through the child-secret
seam, under the shared grammar (20 to 256 bytes of `[A-Za-z0-9_-]`). It is never a manifest value.
D41's key-fragment scan applies. This admits a name only; it admits no Amp connector.

*Superseded by D61/D60: the child-credential list and seam are gone (D61). The one secret
Goal Cup Proxy hands a harness is the recording proxy's credential (D60).*

## D50. **(M2)** Amend D43 ruling 3 for `stdout_json` identity. *(Superseded by D61.)*

A credential may pair with `stdout_json` + `at_launch` identity. One reader of the child's stdout
feeds both the key-fragment scan and the identity matcher, and the identity is read as bytes
arrive. Output holding a fragment is withheld and fails the row. A key-bearing identity line (or a
key-bearing `stderr_line` marker) binds no identity. The per-run config home stays required.

*Superseded by D61: no connector passes a credential, so there is no key scan. A `stdout_json`
identity is read by its own stdout tee.*

## D51. A connector's argv and env are data; review is the control.

A pinned connector's `capture.args`, `goal_flag` and `capture.env` are held to generic rules, not
per-connector allowlist rows. A new connector, a model bump or a new variable is a data-only PR.

- **Rules.** In env: no `OPENSSL_*`, `*KEYLOG*`, code-loading runtime variables (`PYTHONBREAKPOINT`,
  `NODE_REPL_EXTERNAL_MODULE`, `PERL5DB` and siblings) or server names (`*_BASE`, `*_HOST`,
  `*_ADDR`, `*_SERVER`, `*_ORIGIN`, `*_REGISTRY`, `*_URL`). In argv: no certificate-verification
  switches, `keylog`, `notify`, `command`, `hook`, an API base or host without a scheme, and no
  `--host`, `--server`, `--url`. A `goal_flag` may not say it runs, evaluates or loads its value.
  How much the harness may do (model, sandbox, permissions) is not a capture rule.
- **Review sees** what a rule cannot: a dropped flag that capture needs, a value that re-enables
  self-update. These are on the reviewer checklist ([CONTRIBUTING](../CONTRIBUTING.md#reviewing-a-connector-pull-request)).
- **Closed lists stay core PRs with a DECISIONS entry:** the CA modes and
  CA-name shape (`capture_policy::ca_env_problem`), the shared provider host table
  (`providers.toml`), and the redaction rule forms (`harness::RedactionRule`). The field name or
  header prefix a form takes, and a CA variable's name, are connector data (WP12).

Reconsider if a connector PR is ever merged without code-owner review.

## D52. The shipped connectors set no model, effort, sandbox, permission or MCP limit.

A participant's harness runs as they would run it: model free, network on, nothing limited. A
shipped connector keeps only what capture needs: the isolated config home, the recording proxy and CA
variables, the session file, and self-update off. "Model free" means the vendor default, not a
choice the participant can make through the connector.

A tool command therefore runs with the participant's full access. It can reach Goal Cup Proxy's control
file, its own session file, the shared config homes and the real `~/.codex` and `~/.claude`, and
use a tool that ignores `HTTPS_PROXY`. Traffic to an unlisted host is tunnelled and noted
([CHEAT-CHECKLIST](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/archive/CHEAT-CHECKLIST.md)). D57 adds that connectors run chat mode and set no
approval or permission option. The v5 `Launch` fields `allowed_tool_rule` and
`process_handoff_digest` stay readable and are written empty. The verifier names no harness for
them: both present and well-formed, or both absent.

*29 Nov 2026, owner (audit X1-1, G157).* goalcup does not edit, read or note a harness's MCP server
entries. Codex starts a stdio MCP server with a cleared environment, so a model call that server
makes is not recorded and no gap is written. The Codex sheet and the participant guide say so and
give the `env_vars` line that passes the proxy. The rollout still holds each MCP tool call and its
result.

*29 Nov 2026 (X4-1).* Gemini CLI and Qwen Code run with `GEMINI_SANDBOX` and `QWEN_SANDBOX` set to
`false`: their sandbox runs the CLI again where nothing is recorded. The row removes a limit and sets
none.

## D53. Record the harness build in v5.

`Launch` has one optional field, `harness_build`: `program_sha256` (the program file the launcher
resolved), `image_sha256` (the running executable image, read by the daemon at the launch post) and
`platform`. Goal Cup Proxy pins no build. `[capture.executable]` names only `program` and optionally
`version_args`. `Launch.harness_version` is what the harness printed, or `unreported`. The
connector-directory pin stays.

Trade: v0.5.0 froze v5, and every record denies unknown fields, so a v0.5.0 verifier reports
`record_malformed` for a trace with `harness_build`. Goal Cup Proxy and the server ship their own
verifier. Matching builds against a list belongs to the server. Digests cover the registered pid,
not a native binary a wrapper spawns. Any further post-tag field means v6.

## D54. The protocol carries v5 only.

`goalcup-protocol` and `goalcup-verifier` carry no pre-v5 versions, bodies, writers, Git-provenance
or publication types. v5 bytes and every v5 trace's verdict are frozen. A line declaring version 1
to 4 is `capture_envelope_invalid`; any other non-v5 version is `protocol_version_unsupported`. A
removed body in a v5 line is `record_malformed`.

*Amended 21 Oct 2026:* the signed-mode `cutoff_reached_v1` and `finalization_v1` bodies, their
Git and publisher vocabulary and their test-only writers are removed; no product writer ever
produced them. A v5 chain carrying one is still rejected (exit 2), now as `record_malformed` at
that line. The frozen `signed-receipt-*` corpus bytes stay; only `signed-receipt-ack-unkeyed`
changes, by this rule alone (findings and validated prefix, same exit).

## D55. The capture chain rotates into part files.

The first part is `chain.jsonl`; later parts are `chain.<start>.jsonl`, where `<start>` is the
part's first byte in the whole chain, in 20 decimal digits. Parts are contiguous, and their
concatenation is the single file the same records would make. Records and hashes are unchanged. The
writer closes a part at 256 MiB or 30 minutes, only at a durable frontier. Acknowledgements stay in
one `acks.jsonl`.

Acknowledged parts may be deleted locally. Resume then starts at the first surviving record. The
verifier checks links, terminal and acknowledgements, reports `chain_pruned_locally` (incomplete,
exit 1: verify the server copy) and reports a missing middle part as `chain_part_missing`. The
writer never starts a fresh chain over any part file.

## D56. The seal of a clone records its commit and an uncommitted digest.

*Amended by D71 (25 Oct 2026). Goal Cup Proxy no longer clones, and the workspace is the folder the
participant starts from. The admission rule in the paragraph below and the "decided at create"
sentence in the second bullet are replaced: a new entry is admitted if the folder is empty but for
the kit files and holds no `.git`; whether the workspace is a clone is decided at finish, with a
walk budget for a non-clone. The manifest, the digest, the no-program rule and the time budget
stand.*

A participant works in a clone of their own GitHub repository. The workspace is admitted if it is
the root of its own clone (`<workspace>/.git` is a directory and no work tree lies above).
Otherwise the old rule holds: a directory inside a work tree, or holding a `.git` file, or one that
is not empty, is refused.

- **Manifest.** `SealManifest` gains optional `git` (`commit`, `dirty_sha256`, or
  `{"unreadable": "<why>"}`) and, on the baseline only, `home` (name, size and SHA-256 of each file
  of the connector's config home before the run; bounded to 10 000 files, files over 64 MiB size
  only). With `git`, `files` is empty.
- **A clone is never walked, and always seals.** Whether the workspace is a clone is decided at
  create and read back from `baseline.json`. If Git cannot be read, the manifest says
  `unreadable`, the finish still seals, and the verifier makes the trace incomplete (exit 1,
  `seal_git_unreadable` and similar). An agent that breaks its `.git` can only make its own trace
  incomplete.
- **The digest** covers paths that differ from `HEAD` and untracked paths, sorted, with a content
  hash for each. Only `.gitignore` files hide a file. A clean clone digests to
  `sha256(b"diff\0untracked\0")`. Algorithm: `workspace_git.rs`.
- **No program the agent can configure runs.** The agent writes `.git/config`, `.gitattributes` and
  hooks, so the seal runs `git` with a cleared environment, empty `HOME`, no system or global
  config, no transport, `core.fsmonitor=false`, `core.hooksPath=/dev/null`, and only `rev-parse`,
  `ls-tree`, `ls-files`, `hash-object --no-filters` and `cat-file --batch`. Output is capped at
  64 MiB and one deadline covers every call.
- **Time.** `LOCAL_CAPTURE_FINISH_BUDGET` is 180 s; the commit reserve stays 2 s. For a clone the
  drain share (the daemon's ingest drain and the launcher's proxy stop) ends 30 s before the
  deadline, so Git always gets time. A real Codex run showed the recording proxy stop had not: it waited for
  a connection the harness held open until the reserve, and the Git read ran out of time. The
  Hermes marker wait (CONTRACTS C6 para 3) ends one second before the reserve and keeps no floor.

## D57. Connectors run the harness in chat mode and record every session file since the start.

Shipped connectors open the harness in its normal chat mode in the participant's terminal. The
participant types the prompt. Identity is every session file new or written since the run started,
which is safe because runs on a shared home are serialized.

- **Schema (additive, defaults keep old behaviour).** `[capture] interactive = true` (no
  `goal_flag`, no credential, identity `none`); `[capture] resume_args` (appended on continue, same
  checks as `args`); `[[capture.native]] since_run_start = true`; `[capture.home] skills_dir`.
- **Run start.** The create request may carry `native_since` (Unix seconds). A `since_run_start`
  source admits a file once `max(mtime, ctime)`, truncated to seconds, is at or after it. Change
  time is used because an agent can set mtime back but not ctime. Once admitted, a file is read
  whole from offset 0. Without `native_since` the floor is the entry's create time. A value more
  than 300 s ahead of the daemon's clock is refused.
- **Roots are created.** A missing `{config_home}` native root is created at entry create, mode
  0700, through the no-follow directory capability. A symlink or non-directory refuses the create.
- **Goal stream.** The launcher records the fixed marker `CHAT_MODE_GOAL` as the goal stream's
  bytes; the prompt is the first user message in the session file.
- **Walker bound.** `max_dir_entries` is 8192. Discovery rotates, so every entry is examined within
  `ceil(n / max_dir_entries)` polls. A file kept out for good (past `max_files`, or refused) is a
  `LimitExceeded` gap.

Reconsider when two runs share a config home at once.

## D58. A week of stalls never exhausts the producer IDs.

Every recovered wire epoch spends one fresh producer ID and no ID is reused. `MAX_PRODUCERS` (IDs
per entry, ever) is 65 536. `MAX_LIVE_PRODUCERS` (128) bounds producers live at once: the receiver
refuses a handshake while 128 are unsettled, and the sink answers a fresh epoch `Pending` at the
same count. Goal-stream bounds and the native adapter's retry budget stay at 128. A Recovery
naming a predecessor the chain never recorded supersedes every wire producer of the entry, so
lineage walks stay linear. The recording proxy's `MAX_CONNECTION_FAILURES` (10 in a row) still ends the wire
leg. A verifier built before this entry flags a trace with more than 128 producers.

## D59. `NODE_USE_ENV_PROXY` and a shared run home.

- `capture.env` admits `NODE_USE_ENV_PROXY = "1"` and no other `*_PROXY` name or value. A Node
  harness needs it to use the launch's `HTTPS_PROXY`. It names no endpoint (D1).
- `[capture.home] run_home = "shared"` makes the run `HOME` one empty directory per connector,
  kept across runs, for a harness with no home variable. It follows the shared-home rules: runs
  are serialized (D39); the daemon refuses it at the user's `HOME`, under any `real_dirs`, or
  anywhere but directly under `<config_dir>/capture-homes`; the baseline lists it (D56); a
  `{run_home}` native root with identity `none` needs `since_run_start`; a missing root is created
  at create; a credential is refused. It is refused together with `capture.home.env`. A launcher
  that does not know the value refuses it at start.

## D60. The daemon redacts the run's own secret by exact value.

16 Oct 2026. Goal Cup Proxy hands a harness one secret of its own: the per-run proxy credential in
`HTTPS_PROXY` (H8). It never sees, forwards or stores a participant's provider key (D61); the
harness keeps that in its own home. The launcher makes the credential before the capture create and
passes it to the daemon in `run_secrets` (control API v9), in memory only: never a file, a log,
argv, the registry or the chain. Both redactors add every form of it
(`goalcup_protocol::run_secret::encoded_forms`: the value, every byte percent-encoded or
`\u`-escaped in either case, base64 at all three alignments in both alphabets) as literal rules
after the shared and connector rules, compiled once per run. A form matches with one line break
between any two characters: LF or CR LF, raw or escaped with one or two backslashes, because
`base64` wraps at 76 columns and a tool's output reaches a model inside a JSON string, or JSON
inside a JSON string. Each literal is a block (it absorbs the claims it overlaps), and the stream
holds it from its first byte, so a split across pushes is one value and a cut releases none of it;
the longest wrapped form (10 746 bytes) fits `MAX_HELD_BYTES`. The marker is
`<redacted:run_secret>`. The pattern rule `proxy_credential` stays for a reader without the secret
(`spikes/redact.py`). There is no upload-side check: the daemon is the one place a body is redacted,
and the secret is loopback-only and dead once the run ends.

## D61. Hermes runs in chat mode from its own home; Goal Cup Proxy forwards no key.

16 Oct 2026, owner ruling. Goal Cup Proxy never sees, forwards or stores a participant's provider key.
Hermes runs however the participant set it up, as Codex does (D39, D57).

- **Chat mode.** `hermes chat` opens Hermes's classic REPL (`--tui` is not passed; a
  participant's own `display.interface: tui` writes the same session file). The connector has
  `interactive = true` and `resume_args = ["--continue"]`, measured to resume the most recent
  session. No `-Q`, `goal_flag`, `--provider` or `--model`.
- **Its own home.** `config_home = "shared"` (`<cfg>/capture-homes/hermes-cli`), never seeded:
  the seed files and `[capture.credential]` are gone. `goalcup prep` opens Hermes there. With no
  provider it asks `Run setup now? [Y/n]` and runs its own wizard, which keeps the provider and
  model in `config.yaml` and the key in `.env`. Hermes loads `.env` itself; no launch passes it.
- **Identity.** `none`, with the native source `sessions/session_*.json` and `since_run_start`:
  the only identity an interactive profile takes (D57). The banner prints `Session: <id>` on the
  terminal, which Goal Cup Proxy does not read. Runs on the shared home are serialized, so every
  snapshot new or written since the start is the run's. A `request_dump_*` file is never matched.
- **`capture.configure` (schema 1, additive).** A chat-mode connector may list up to 4 commands
  of its own program (each 1 to 16 arguments of at most 256 bytes, held to the `args` rules, no
  template). `goalcup prep` runs them in the harness home after the participant's setup exits 0;
  `goalcup start` and `goalcup continue` run them again before each launch. They get the harness's
  environment without a proxy or CA variable, stdin `/dev/null`, a process group of their own and
  60 seconds each; their output goes to `<cfg>/prep.log` or the run's `host.log` only. A failure
  leaves the prep step `fail` (the home is not ready) and refuses the start before any launch.
- **What configure may change (carve-out from "Hermes runs as the participant set it up").** Only
  how the harness stores its session: capture and storage settings. Never how the agent behaves:
  not the model, the provider, the tools, the prompts, or whether compression is on. Core refuses a
  configure argument that has `model`, `provider`, `base_url`, `api_key`, `key`, `token` or
  `secret` as a `.`- or `=`-separated part (`CONFIGURE_DENIED_KEYS`, any case); review is the
  control for the rest.
- **Hermes's two commands** (Hermes 0.19.0; neither setting has an environment variable):
  - `config set sessions.write_json_snapshots true` (default off): without it there is no
    session file to record.
  - `config set compression.in_place false` (default on). An in-place compaction keeps the
    session id with fewer messages, and Hermes never rewrites a snapshot that holds more
    (`run_agent.py:2754`), so the file stops changing and the native leg loses the rest of the run
    with no gap. With it off, a compaction starts a new session id
    (`agent/conversation_compression.py:1247`) and so a new `session_<id>.json`
    (`run_agent.py:2723`), which the native source reads from the run's start. Whether and when
    Hermes compacts stays the participant's.
- **What it gives up.** No key, so no key scan (D41) for Hermes. The daemon's shape rules still
  remove a key printed raw or JSON-escaped; a key the agent encodes (`base64`, hex) is not
  matched, because Goal Cup Proxy never knows its value (CHEAT-CHECKLIST). Hermes's own defaults now
  apply where the seed turned them off: title generation (an auxiliary model call), compression
  (each compaction now starts a new snapshot file, above), the `tirith` scanner download and the
  remote model catalogue. Model traffic is recorded for the `providers` rows only (DeepSeek) while
  `HERMES_CA_BUNDLE` replaces Hermes's roots, so another service the participant picks fails its
  TLS handshake until the connector reads the model host from Hermes's own config.
- **Baseline.** The home's `auth.json` is listed in the uploaded baseline by name, size and SHA-256
  only (D56), as Codex's `auth.json` is: its bytes are hashed, never copied. The home's `.env` is
  listed by name and size only, never hashed (D71 withdraws the hash).

- **No credential mechanism.** The schema refuses `[capture.credential]` (in the base profile
  and in a platform override) with "a connector may not pass a provider key; the harness keeps
  its own login in its home". The launcher reads no provider key from its own environment and
  hands none to a harness; the child's environment is built from nothing (D36), so a key the
  participant's shell exported never reaches it. With no key in hand there is no key-fragment
  scan (`key-scan.txt`), no secret-aware tee and no keyed-run upload rule: every run uploads
  under the same rules. Redaction of what the harness itself sends (D36, D60, `masked_key`) is
  unchanged.
  - *Superseded: the harness gets the participant's environment; see [CONNECTOR-SCHEMA](CONNECTOR-SCHEMA.md#variables-the-code-owns).*

This supersedes D40's Hermes clause, D41's seed and key-scan clauses, D43 ruling 2, D49 and D50.

## D62. Goal Cup Proxy records the model service the harness's own config names.

16 Oct 2026, owner ruling, for Hermes and every later harness: no provider list, and no tracking
of what a harness offers. The participant picks the model service in the harness; Goal Cup Proxy
records that service and nothing else.

- **The field.** `capture.model_host_from = { file = "<path in config_home>", key = "<dotted
  key>" }`, schema 1, additive. `goalcup start` and each `goalcup continue` read that one value,
  before anything is created. It must be an `https` URL; its host joins the intercepted hosts for
  that segment only (with its port for the start probe), and its path is the base the recorded
  paths sit under (`<base>/chat/completions`, `/messages` and `/responses`, also under
  `<base>/v1`, carry their wire hints; the rest of the base is recorded with none). A host the
  connector lists in `capture.hosts` keeps its reviewed row. With the field, `capture.hosts` may be
  empty. It needs `config_home = "shared"`, the home the participant's own setup writes.
- **Everything else is a tunnel.** Git, package registries, web fetches and update checks pass as
  opaque tunnels, counted in `proxy admission:` and never opened or recorded, as before.
- **The reader.** One regular file (no link, at most 1 MiB), one key. YAML by a small
  block-mapping lookup in `crates/goalcup-cli/src/model_host.rs` (no YAML crate); JSON and TOML by
  `serde_json` and `toml`, which the binary already links. Only `host:port` is ever logged
  (`model service: <host>:<port> (<key> in <file>)`); a userinfo, the path and the query are not.
  The file's name and the key may not name `auth`, `credential(s)`, `secret(s)`, `token(s)`,
  `key(s)`, `api_key` or `env`: Goal Cup Proxy reads an address, never a key file or a key.
- **Refused at start.** A missing value, a non-URL, plain `http` (only `HTTPS_PROXY` is set, so it
  would bypass the recorder), a loopback name, an address literal, a single-label name, a Goal Cup
  host or an authentication host: "`<display name>` is set to use `<scheme>://<host>:<port>`,
  which Goal Cup cannot record: `<reason>`. Goal Cup records only an https model service that is not on
  this computer. Run goalcup setup --harness `<id>`, choose such a service there, then run the
  command again." `goalcup setup` makes the same check: while the value cannot be recorded the
  home is not ready, and prep says why and opens the harness again. What is checked is the
  address the config names, so a run never starts with that address tunnelled unrecorded. It is
  not a check of every host the harness reaches: a login the harness refreshes at another host
  (an OAuth provider's token endpoint) tunnels, and under a replace-mode CA such as Hermes's that
  refresh fails (`docs/harnesses/hermes-cli.md`, known gaps; TODO Known issues).
- **A switch mid-run.** The file is not read during a run. A service switched to inside a session
  (Hermes's `/model`) is a tunnel until the next segment: the participant exits the harness and
  runs `goalcup continue`, which reads the config again (PARTICIPANT-GUIDE, section 6).
- **Hermes.** `{ file = "config.yaml", key = "model.base_url" }`, which Hermes's setup and
  `/model` write. API-key services are what this delivers; an OAuth-login service may fail its
  token refresh (above), pending a test-round run. `providers = ["deepseek"]` is removed: with `HERMES_CA_BUNDLE` in replace mode
  any service the participant picks other than a listed one failed its TLS handshake, and a listed
  one the participant does not use was only probed at start. `[capture.ca]` stays in replace
  mode: the approved host is decrypted by the recording proxy, so Hermes trusts it through the recording proxy CA.
- **The default.** The connector template and HARNESS-ONBOARDING make the field the default for
  any harness whose model service is the participant's choice; the facts sheet asks where the
  harness saves it. `providers.toml` stays for a harness that can reach one fixed service.

This supersedes D61's "model traffic is recorded for the `providers` rows only" for Hermes.


## D63. A signed receipt must describe the Launch it anchors.

17 Oct 2026, Review 13 C-02: the capture reader compares each Launch with its verified receipt.
`connector_id` must equal `profile_id`, and `manifest_sha256` must equal `profile_digest`.
When the receipt signs `connector_dir_sha256`, Launch must carry that same digest. Older receipts
without a directory claim stay valid, including when Launch carries a digest. This binds existing
claims to each other; it does not independently hash a connector, add a pin check to integrity,
change receipt head binding, or change the existing optional run-key rule.

A contradiction is invalid with `receipt_launch_mismatch`, before the Launch reaches research
callbacks. This deliberately tightens the v5 reader under the format-freeze exception in
CONTRACTS: previously accepted contradictory receipt/Launch pairs now fail. The historical corpus
bytes are preserved. `signed-receipt-ack-finalization` and `signed-receipt-key-agrees` both sign
placeholder `11…11` profiles but launch `cc…cc`; their expected verdicts become invalid. The
run-key mismatch case keeps its earlier `record_field_invalid` precedence. Dynamic signed tests
use coherent profile claims and cover matching tuples, each contradiction and legacy absence.
No record schema, canonical bytes, receipt signature domain, server API or local-only verdict
changes.

## D64. No server error stops a run or ends its upload.

21 Oct 2026, owner ruling (event readiness plan, WP-A, invariant I1): "the server should REALLY not
fail; the run should continue and we hotfix the server." Only two things stop a run: a heartbeat
answer that says `stop` (its deadline, or `reason: "replaced"` for a run a newer start replaced),
and the run's own count to its deadline (`LocalDeadline`, WP11). The participant can still end the
agent, and the disk watch still stops it on a nearly full disk with the run left open, as before.

- **Every other answer is asked again.** Any status (`401`, `404`, `410`, `413`, any `5xx`), a
  timeout or no connection: the run keeps recording on the participant's machine, and the
  uploader and the heartbeats ask again with the existing backoff (60 s doubling to 15 min, with
  jitter, never under `Retry-After`). The Worker's error code is not read for this, and a route a
  bad deploy lost answers `404` like any other refusal. So does a local chain that does not
  continue the server's copy, and an acknowledgement that does not verify: the server's position
  is read again before the next try, since a fixed server may say otherwise.
- **The wrap-up** after the stop asks the same way until it runs out (`Policy::wrap_up`); what is
  left is sent later by `goalcup upload`.
- **`goalcup upload`**, run by hand with a person waiting, still gives up on `401`, `404` and `410`
  and on those two disagreements, and says why (`ServerError::ends_manual_upload`).
- **Said, not silent.** Three refusals in a row of one status (a `4xx` other than `429`) on the
  upload's calls or on the heartbeats are said once in the terminal and kept as a `PROBLEM:` line
  in `goalcup status`: the server refuses the run's uploads, recording continues on this computer,
  nothing is lost. An answer that works clears it.
- **Measured.** `host.log` gets one line per stored chunk with its chain bytes and compressed
  bytes; never content or keys.

This supersedes the earlier behaviour, which no decision recorded: a heartbeat answered `401` or
`410` stopped the run ("the server closed this run"), and a `401`, `404` or `410` to any upload
call ended the run's upload for good. A server that must end a run says `stop` in a `200` answer.

*Superseded in part by D65: the disk watch no longer stops a run; it pauses the agent.*

## D65. On a nearly full disk Goal Cup Proxy pauses the agent and resumes it by itself.

21 Oct 2026, owner ruling (event readiness plan, WP-C): when the disk is about to fill, Goal Cup Proxy
pauses the agent so that nothing happens unrecorded, and resumes it by itself when space returns.
This is an exception to the hard rule "Goal Cup Proxy records and never manages the agent"
(`AGENTS.md`); D66 is the other.

- **Freeze, not prompt.** The watch tick (every 30 s) sends `SIGSTOP` to the harness when less
  than 1 GiB is free beyond the run's reservation, and `SIGCONT` once more than 3 GiB is free
  again. Nothing is typed to the agent, nothing is killed, and the participant does nothing but
  free space. The terminal says once: "The disk is almost full, so your agent is paused. Free
  some disk space outside your run's folders, and do not delete anything the agent made; it
  resumes by itself. If your agent seems stuck afterwards, type keep going." (The words on where
  to free space were added on 22 Oct 2026, participant review A7.)
  `goalcup status` keeps it as a `PROBLEM:` line, and the run's `state.json` has
  `disk.disk_paused`, until the agent resumes.
- **Best effort.** The processes paused are the ones the termination code reaches: the root process
  Goal Cup Proxy spawned and its descendants in a `ps` walk (twice, so a child forked during the first
  pass is caught), and the harness's own process group when it has one. A process that left the
  tree (detached, daemonized, or reparented to `goalcup start` by the Linux subreaper) may escape
  and keep running.
- **Never paused at the end.** Before anything ends the harness (the deadline, a newer run
  replacing it, the harness's exit, the end of `goalcup start`) the agent is continued and never
  paused again, because a stopped process does not act on the termination signal. A chat-mode
  harness stopped by this pause is not continued by the host's wait, which still continues a
  harness that suspends itself.
- **The disk stop verdict is removed.** A run no longer stops when the reserve is drawn down, the
  disk is below the floor and nothing was acknowledged for 30 minutes. A run never stops for the
  disk; the pause and, if the disk still fills, the `StorageFull` gap are the record. This
  supersedes the disk-stop clause of D64.
- **Not covered.** A `goalcup seal` typed in another terminal while the agent is paused reaches
  the daemon, not the host's pause: the agent gets the termination signal frozen and is ended at
  the end of its grace. The host continues what is left once the root has exited.

## D66. The agent may ask how much time is left; nothing is pushed to it.

21 Oct 2026, owner ruling: the agent may ask how much time its run has left. Goal Cup Proxy never
pushes anything to the agent. This narrows D25 for one value, and it is the second exception
to the hard rule "Goal Cup Proxy records and never manages the agent" (`AGENTS.md`), after D65:
the agent pulls, and nothing is sent to it.

- **Pull only, the same for every harness.** Every recording launch, whatever the connector, gets
  `GOALCUP_TIME_LEFT_FILE`: a file at `<config dir>/time-left/<run_id>`, in a private (0700) folder
  outside the workspace and the evidence and beside neither the run's credential nor
  `control.json`. No connector names it (`GOALCUP_*` is refused in `capture.env`); there is no
  per-harness code.
- **Only these values.** The watch tick (every 30 s) writes `seconds_left` from the server's count
  kept in `state.json` on the continuous clock, `deadline_at` (the server's value, parsed as a date
  and written again), `as_of` (when it was written), and `practice=1` for a practice run (from
  the run's own record). No other string from the server is written. When the count says nothing
  (after a reboot) the file is removed.
- **The agent asks.** `goalcup time-left` reads the file through the variable and prints one line
  ("About 41 h 12 min left (the run stops at 2026-11-14 00:00 UTC). Push your work often; work not
  pushed when the run stops is lost."; a practice run, which has no repository and no token, gets a line saying
  there is nothing to push, instead) and exits 0; a
  missing file, or one written more than 5 minutes ago, is "unknown right now" and exit 1. The goal-cup skill tells the agent the command
  exists. The skill reaches only harnesses with a `skills_dir` (Codex, Claude Code); Hermes and Amp
  need a skills folder measured locally before their connectors get one.
- **The same answer as a tool** ([fix plan v9](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/research/results/2026-10-22-fix-plan-v9.md)).
  `goalcup mcp` is a read-only MCP server on stdin and stdout whose one tool, `time_left`, returns
  what `goalcup time-left` prints, so the agent can ask whatever its `PATH`. The participant adds
  it to the harness's MCP servers (D67: `goalcup prep` prints the lines from the connector's
  `participant.time_left_tool`, and nothing writes them). The skill names the tool first.
- **`goalcup seal` refuses inside the harness.** Every recording launch also sets
  `GOALCUP_IN_HARNESS=1`, and `goalcup seal` refuses under it and names another terminal, so the
  agent cannot end its own segment by accident. A seal from another terminal, and the host's own
  seal at the end of a run, are unchanged.

## D67. Goal Cup recommends running without permission prompts; the participant sets it.

22 Oct 2026, owner ruling: "it should really tell users how to set up their harness, so we can
recommend how to achieve it but they do it, we dont change harness settings". Answering a
permission prompt is typing, and the participant may type only "keep going" (RULES), so a harness
that stops to ask for approval stalls until its deadline (lx-codex and lx-claude, 22 Oct:
[results](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/research/results/2026-10-22-local-test-day.md),
[plan v4](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/research/results/2026-10-22-fix-plan-v4.md)).

- **Goal Cup recommends, the participant configures.** Each harness doc
  (`docs/harnesses/<id>.md`, "Run without permission prompts") names the exact setting and where it
  lives. A connector may list those settings as `[[participant.no_prompts]]` (a file in the shared
  config home, a key, the accepted values; read like `capture.model_host_from`, D62). `goalcup
  prep` reads them and, when one is not set, adds one recommendation with the doc's link to the
  harness home step. It never changes the setting and never fails or holds back a step for it.
- **One setup guide for participants** (fix plan v8). HARNESS-SETUP (deleted; see [CONNECTOR-SCHEMA](CONNECTOR-SCHEMA.md#variables-the-code-owns)) gathered
  every setting a 168-hour run needs, per harness. Prep's recommendation links to the harness's
  section there, named by the connector's `participant.setup_section`, and prep's harness step
  always points to it ("Before a long run, read ...").
- **Goal Cup never writes a participant's harness permission settings.** No connector field,
  configure command or launch option sets them (D52, D57 stand).
- **The test kit's own cells are the organiser's.** `scripts/kit_settle.py` sets them in the kit's
  tracker homes, like the cheapest-model rule: those are not participant homes.

## D68. The connector contract is locked at schema 1.

*Proposed 22 Oct 2026, owner to approve.* Owner: "bring your own harness, not limited to these
four". Adding a harness must stay a data change that core changes do not break.

- **The contract** is [CONNECTOR-SCHEMA, "The connector contract"](CONNECTOR-SCHEMA.md#the-connector-contract):
  the fields, the launch environment, the homes, native roots, hosts, `[participant]` and the
  decoder hooks a connector may rely on.
- **Compatibility.** While schema 1 is read, a connector that loads today keeps loading and
  launching with the same meaning. Schema 1 may only grow (a new optional field, a wider bound, a
  new closed value). The one exception is a tightened core policy row (a deny list or trust
  table): it keeps schema 1 but follows the deprecation rule, with notice and a warning before
  it refuses, unless the owner rules that waiting is unsafe.
- **Deprecation.** A field is retired by a DECISIONS entry, at least one release and 14 days of
  notice (none during an event), a `doctor` warning, then `schema_version = 2` with every
  in-tree connector migrated in the same PR. A security tightening follows the same rule; the
  owner may waive the notice when waiting is unsafe.
- **Held by tests.** Five frozen schema-1 fixtures for harnesses nobody ships
  (`crates/goalcup-cli/tests/fixtures/schema-1-connectors/`; D74 added `schema1-wire-only`) take the connector contract through
  `--dev`, beside every shipped connector. A connector made from the contributor template loads
  with no Rust change, and no core literal names a harness (`no_family_literals.rs`). A change
  that fails one of them is a break, not a test to update.
- **Settled by [D70](#d70-the-release-is-the-list-the-server-refuses-old-versions-in-the-competition---dev-never-competes).** A connector runs without `--dev` only when a release pins it, and the
  release is the list: a participant's own harness needs a merged PR and a release, and releases
  continue through the cup. `--dev` admits an unpinned connector and relaxes three load rules
  (`Origin::Dev`): the interpreter refusal for `program`, the argument path rules, and the loopback
  and single-label host refusal. A `--dev` run never competes, and any member may run one for
  practice or test.

## D69. Goal Cup Proxy holds no keys; the agent pushes with the participant's own git login.

*Partly superseded by D71 (25 Oct 2026). The git login, the clone, the push check at start, the
practice folder's git isolation, the five login variables, the work folder and its keys file are
gone: the agent pushes with the participant's one-repo token from the project folder. Goal Cup Proxy
still holds no key, setup still has four steps and no GitHub, and a real run still names its
own repository at start. Read D71 for those clauses.*

23 Oct 2026, owner ruling ([plan](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/archive/2026-10-23-simple-setup.md), archived): "goalcup observes, it
should not store any key and should not pass keys anywhere. The agent can push to any repo, that's
ok." Goal Cup Proxy reads, stores, logs and passes no key, GitHub token included.

- **`goalcup setup`** (once `goalcup prep`, still a hidden alias) has four steps: this computer
  (it runs `goalcup login` when needed), the harness, signing in to it, and this machine. It needs
  no GitHub. It makes `<work folder>/.env.local`, empty but for a comment, mode 0600, when it is
  missing, for keys the participant gives their agent, and never reads it.
- **GitHub at `goalcup start`, for a real run only.** Before the approval, start asks the name of a
  new, empty, public repository (or takes `--repo`), finds the participant's GitHub user from
  their own login (`ssh -T git@github.com`, then `gh api user`; with neither, it prints how to set
  one up and looks again), opens `github.com/new` with the name filled in when it does not exist,
  and checks it: public and empty by GitHub's open API with no login (a rate limit is said and
  passed on: the server checks public at open, the clone checks empty), then with no branch by
  `git ls-remote --heads` (GitHub's `size` can read 0 just after a repository is created with a
  README) and pushable by a dry-run push. Both run the agent's own git, in the environment the
  launch builds (a scratch `HOME` and the variables below), so a login only the participant's
  shell has fails here and not at the agent's first push. Each real run gets its own repository; `prep.json` keeps the last name only to
  suggest the next. A Ctrl-C at any of its questions or checks ends the start with nothing
  created.
- **The clone is the participant's own git.** Over SSH when their SSH login works, otherwise
  HTTPS. No credential helper and no token is written to it. `.env*` goes in its
  `.git/info/exclude`. A practice run clones nothing: its folder is a new local repository with
  no remote and an author of its own (`Goal Cup practice <practice@goalcup.invalid>`), and the
  server is told the organisers' practice repository as its `repo_url`. Its agent gets no git
  login by default: none of the variables below; `GIT_CONFIG_NOSYSTEM=1`, because the system git
  config (Apple's or Homebrew's git sets `credential.helper=osxkeychain`) would hand it the
  participant's keychain login; and, in the folder's own git config, an empty `credential.helper`
  and `core.sshCommand = ssh -F /dev/null -o IdentitiesOnly=yes -o IdentityFile=none -o
  BatchMode=yes`, because OpenSSH reads `~/.ssh` from the user database, not from `HOME`. The
  agent runs as the participant, so one that tries hard can still get around this.
- **The environment is still built from nothing (D1, D36, D38, D61), plus exactly five ways to
  the participant's git login**, as paths or sockets and only when set or present, and never for
  a practice run: `SSH_AUTH_SOCK`; `GIT_CONFIG_GLOBAL`, their own or their `~/.gitconfig` (else
  `~/.config/git/config`; with both, start says the second is not used); `GH_CONFIG_DIR`, their
  own or `~/.config/gh`; and `XDG_RUNTIME_DIR` and `DBUS_SESSION_BUS_ADDRESS`, which a Linux
  keyring helper needs. A token variable such as `GH_TOKEN` is not carried.
  - *Superseded: the harness gets the participant's environment; see [CONNECTOR-SCHEMA](CONNECTOR-SCHEMA.md#variables-the-code-owns).*
- **What it gives up.** The agent can push to any repository the participant's login can (the
  owner accepts this). A `git config --global` the agent runs writes the participant's real git
  config, which `GIT_CONFIG_GLOBAL` names. A push over SSH is not seen by the recording proxy; the judged commit is
  read from GitHub's API, not from recorded traffic. A dry-run push is git's own check of the push
  connection, made with no key of Goal Cup's; whether GitHub refuses it without write access was
  not measured against GitHub here.
- **Old clones.** The hidden `goalcup git-credential` still answers from `github.json` for clones
  made before this, and nothing writes that file any more. It can be removed after the event.

## D70. The release is the list; the server refuses old versions in the competition; `--dev` never competes.

*Owner, 23 Oct 2026; cut down 25 Oct 2026.* Settles D68's open pin question
([design](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/research/RELEASE-IS-THE-LIST.md)). A connector is accepted by being merged and shipped in
a release, as before. Releases may continue through the cup, and the 6 Nov release is not a
cutoff; a merged connector ships in the next point release.

- **Old versions.** The Worker's `MIN_COMPETITION_VERSION` (a `wrangler.toml` var, empty until
  set) refuses a competition device request and a competition open from an older goalcup
  (`TOO_OLD`, with the install line). It is set to `0.7.0` once 0.7.0 is released, because 0.6.1
  clients use the clone flow and never send `dev`. `continue` is not checked, so a running run is
  never cut off. *26 Oct 2026:* the cup's minimum will be `0.7.1`, not `0.7.0`. It is set through a
  PR only once `releases/latest` serves 0.7.1, then deployed
  ([worker README](../server/worker/README.md#set-the-minimum-competition-version)).
- **Never update over a run.** `install.sh` refuses to replace a goalcup that is recording a run
  (`--force` overrides). The released 0.6.1 installer has no such guard, so a 0.6.1 dry-run player
  is told to seal before they update. From 0.7.0 to 15 Nov 2026 a release keeps
  `CONTROL_API_VERSION` (12), pinned by tests, so a forced update still talks to the running
  daemon.
- **`--dev` never competes, and anyone may use it for practice or test.** The Worker refuses a
  `dev` competition run (`DEV_COMPETES`); the CLI sends `dev` on open and continue, and refuses
  `--dev` on a competition start before the approval. There is no admin check: a harness author
  who is any member can try an unpinned connector with `--dev --practice`, which counts for
  nothing.
- **Practice proves the harness.** Practice runs use shorter "no session file" thresholds (five
  requests, three minutes), so a silent harness shows within minutes.
- **Cut from the 23 Oct design:** the latest-release nudge, known-bad harness versions
  (`bad_versions`; HARNESS-SETUP names Hermes 0.19.0 and the practice thresholds catch the rest),
  the practice reminder at start, and admin-only `--dev` (it would block the authors the owner
  wants). D43 ruling 4 (a server list of digests) is withdrawn.

## D71. The project folder is the workspace; the agent pushes with the participant's one-repo token.

*Owner, 25 Oct 2026 (the 0.7 plan, OD1 to OD9).* Amends D69 and D56. The 24 Oct real-machine round
failed in D69's git work at start (R2: the login hunt, the dry-run push and the clone on a real
Mac), and in the recorder's 30 s idle timer, which ran out while a participant waited at the
approval (R1).

- **The workspace is the folder `goalcup start` runs in**, for real and practice runs. Goal Cup
  Proxy makes no commit or push there and runs no git but a read to seal it: no clone, no
  `.git/info/exclude`, no push test. The agent runs
  `git init` and pushes. Its run folders (the harness `HOME`) go to `<config>-runs/`, outside the
  project, and `--work-root` and the `work_root` field are gone (an old `prep.json` holding one is
  read and ignored). The recorder starts after the approval, not before.
- **The folder rule**, checked before the device request so a bad folder costs no approval, for a
  practice run too: empty but for a `.gitignore`, a macOS `.DS_Store` and key files (`.env`,
  `.env.*`; `.envrc` is not one); not inside a git worktree; not beside goalcup's own
  folders; every `.env` file covered by a `.gitignore` line (`.env*` does it; the refusal prints
  `.env` and `.env.*`). A real run's folder must also hold exactly one plain `GH_TOKEN=<value>` line; a practice run needs
  none. A key file (`.env`, `.env.*`, and git's `.git-credentials`) is listed by name and size and never hashed:
  in the baseline, in the seal's walk, in a clone's uncommitted digest (where its entry is
  `size:<n>`) and in the harness home's baseline. That withdraws the part of D61 that hashed the
  home's `.env`. A new entry with a `.git` is refused. A continued run needs
  only that the folder exists, because the agent may exit before it runs `git init`.
- **One documented push path.** A GitHub fine-grained token for the one cup repository, Contents
  read and write, 30 days, saved as `GH_TOKEN` in the folder's `.env.local`, made after the
  repository exists. The participant deletes it after the run. `git add -f` of `.env.local` is a
  named residual (RULES, Keys).
- **Nothing of the participant's git login is passed.** The five variables (`SSH_AUTH_SOCK`,
  `GIT_CONFIG_GLOBAL`, `GH_CONFIG_DIR`, `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`),
  and the practice git isolation are removed. Every launch instead sets `GIT_TERMINAL_PROMPT=0` (git fails rather than asking on the harness's
  screen), `GIT_CONFIG_NOSYSTEM=1`
  (Apple's and Homebrew's system git config name a keychain helper) and a `GIT_SSH_COMMAND` that
  reads no config and offers no key, since `ssh` finds `~/.ssh` from the user database and not
  from `HOME`; a connector cannot name a `GIT_` variable. So the token limits what the
  agent can push with it to one repository. It does not limit what the agent can push with
  the participant's own SSH key (see the correction below). The agent still runs as the participant and can read
  what the participant's programs can read (RULES, Privacy). The agent has no global git config and sets `git config user.name` and
  `user.email` in its repository. `start` prints, for the participant's prompt, the repository, the
  token file, the owner's name and GitHub private commit address (an organization's, when it owns
  the repository), a credential helper line scoped to `https://github.com` that reads
  `GH_TOKEN` from the key file at each push, and `git remote add`. The helper reads only a plain
  `GH_TOKEN=<value>` line, so `start` refuses any other form before the approval.
  D69's no-keys rule for Goal Cup Proxy, the four-step setup and its lack of GitHub stand.
  **Corrected 26 Oct 2026: D69's "agent can push to any repo" cost is not gone.** The token is
  limited to one repository, and Goal Cup passes no git login. But the agent runs as the
  participant, and OpenSSH reads `~/.ssh` from the account, not from `HOME`. On a Mac with an
  SSH key, the agent overrode `GIT_SSH_COMMAND` unprompted within about two minutes and used
  the participant's own key; a dry-run push to any of the participant's repositories, a private
  one the token cannot reach included, would have succeeded. Nothing was pushed
  ([results](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/research/results/2026-10-26-mac-retest.md)). So no document may say the agent can
  reach only the run's repository. Mitigations today: a passphrase or per-use confirmation on
  the SSH key (for example the 1Password SSH agent with approval), or the Docker cell. Planned:
  a start-time warning (0.7.x) and a macOS sandbox for the agent (later). Setup no longer makes a keys file.
  The hidden `goalcup git-credential` and the `github.json` loader stay until after 15 Nov for
  runs started on 0.6.1.
- **The repository must be empty when the run opens.** The CLI checks before the approval with
  GitHub's commits API (409 is empty, 200 is not) and the Worker checks again at open. There is no
  pre-start push flag.
- **Amends D56.** Whether the workspace is a clone is decided at finish, not at creation. A
  workspace with a `.git` directory at its root seals by Git within the existing budget. Any other
  seals by walking, with a limit of 50,000 files and a deadline, which is the finish deadline less
  `FINISH_COMMIT_RESERVE`; a walk that hits either is recorded as capped, never as an error.
  The record is an optional `capped` field of `seal.json` (`file_limit` or `deadline`), absent
  from a whole walk and a clone, so a seal without it keeps its bytes. It joins v5 without a v6,
  as D56 did, and the cost is accepted: a verifier older than 0.7 reports
  `seal_manifest_mismatch` on a capped seal. The 0.7 verifier reports the field as `seal_capped`
  and the informational finding `seal_walk_capped`, which changes neither the integrity nor the
  exit code.
- **Two run secrets.** The recorder redacts, by value and in every common encoding, the run's
  proxy credential and, for a run on a server, the token in the key file (`MAX_RUN_SECRETS` is 2).
  A token added to the file after the start is covered by its pattern only, and so is every token
  after a daemon restart, since a reopened entry has no run secrets; fine-grained tokens start with
  `github_pat_`, which the patterns cover. Goal Cup passes the agent no git login but does not
  claim it cannot reach one: the agent runs as the participant.
- **`--dev` and old versions.** A `--dev` competition start is refused before the approval when a
  server is configured, and the server refuses it too (D70).

## D72. Launch prep: the latest Hermes records through a trust entry and a fresh gateway.

*26 Oct 2026, the 0.7 small patch.* Amends D61 for Hermes 0.22. Hermes 0.22 runs every model call
in a gateway process, one per `HERMES_HOME`, which keeps the environment of whoever started it;
and on macOS it ignores `HERMES_CA_BUNDLE`, trusting only a provider entry's `ssl_ca_cert`
(`agent/ssl_verify.py` `resolve_httpx_verify`). Measured on 26 Oct (staging practice run 3,
Hermes v0.22.5, DeepSeek): with no old gateway running and a `providers:` entry for the model's
`base_url` whose `ssl_ca_cert` names a file holding the run's proxy CA, the run recorded 1.2 MB of
model calls with no certificate error.

- **`[launch_prep]`** (schema 1, additive, D68): an optional top-level table. `ca_file` names one
  `.pem` file in the config home that goalcup gives the run's recording-proxy CA (alone, PEM, mode
  0600, through a temporary file and a rename, never following a link) at every start and
  continue. `commands` (at most 4) run as `capture.configure` runs (D61: the harness home, no
  proxy, stdin `/dev/null`, 60 s each, output to `host.log`), after it and before the launch, at
  every start and continue, never at setup. A command that fails is logged in its template form
  and the run goes on, because an older harness may lack the command. goalcup's own log line
  never holds the URL or the path; the harness's own output, also in `host.log` (local, 0600,
  never uploaded), may.
- **Two templates, one narrow exception.** A command argument may be exactly `{model_base_url}`
  (the `https` URL `capture.model_host_from` read: host, port unless 443, path; no userinfo or
  query) or `{ca_file}` (that file's absolute path), and only right after its key: an argument
  with no `=` whose last `.`-separated part is exactly `base_url` or `ssl_ca_cert` respectively.
  The deny lists admit that one word (`baseurl`, `cacert`) in that key and nothing else. So the
  only value such a key can get is goalcup's own.
- **Why D1 stands.** The `base_url` written is the one the participant's own config already
  names, as the key of a trust entry: where the harness sends its calls does not change, and the
  harness still reaches the model service only through `HTTPS_PROXY`. The CA file is the trust
  `capture.ca` already hands the harness, in the form this harness reads.
- **`warn_missing`** (schema 1, additive): a native row may say `warn_missing = false` (default
  `true`). Then a run that records model calls and no file of that source gets no "no session
  file" `PROBLEM:` line. The file is still read when it is written.
- **The Hermes connector.** `ca_file = "recorder-ca.pem"`; commands `config set
  providers.recorder.base_url {model_base_url}`, `config set providers.recorder.ssl_ca_cert
  {ca_file}` and, last, `gateway stop -y`; `warn_missing = false`. The names say `recorder`
  because a connector may not name the tracker (F7). `HERMES_CA_BUNDLE` and the
  `sessions.write_json_snapshots` configure command stay for Hermes up to 0.21.0, which still
  writes its session file. Hermes 0.19.0 has no `-y` on `gateway stop` and exits 2: logged only.
  The same failure in `after_exit` (0.7.1) also bounds the proxy's stop short, which cuts nothing
  on 0.19.0 (it has no gateway holding calls open), so the participant is told nothing.
- **Known limits** (each shows as the "no model calls recorded" line, none is silent): a
  participant's own provider entry for the same URL is matched first; a bare `provider: custom`
  may treat the `recorder` entry as the URL's owner (not verified); Hermes's native Anthropic
  client ignores `ssl_ca_cert`, so Hermes 0.21.6 and later on the Anthropic provider record
  nothing; a model URL with a query or a `user@` part does not match. `goalcup continue` opens a new Hermes session
  on 0.21.1 and later, which write no session file. A gateway another process starts between the
  stop and the launch keeps its old environment (CHEAT-CHECKLIST).
- **The entry stays.** The `recorder` entry stays in Goal Cup's Hermes home after a run, naming
  that run's now stale CA. Since 0.7.1 the run's gateway is stopped when Hermes exits; only when
  that stop failed may it stay up pointed at the closed recording proxy. Hermes opened there outside a run (a second `goalcup setup`) may not reach the model
  until `HERMES_HOME=<home> hermes gateway stop -y`; the next start fixes both by itself.
- **Not in 0.7.0:** reading Hermes's `state.db`, a post-run gateway stop, a per-run Hermes home, a
  Hermes version gate, a verifier finding, and setup writing Hermes's other keys itself.
- **26 Oct 2026, 0.7.1: the gateway is stopped after Hermes exits.** Measured with v0.22.5: after
  `hermes chat` was killed, its detached gateway (parent pid 1, its own process group) kept the
  agent's turn going and two connections to the recording proxy open, and `goalcup start` waited
  silently after the support heading until they closed (up to the gateway's 600 s idle exit).
  So `[launch_prep]` gets `after_exit` (optional, at most 4 commands, the `capture.configure`
  rules with no template): run in the harness home, as `commands` run but 15 s each, every time
  the harness exits (its own quit, a crash or a signal, goalcup's stop at the deadline), before
  goalcup waits for the recording proxy to drain and seals the part. A failure is logged in
  `host.log` and the run goes on. The Hermes connector says `after_exit = [["gateway", "stop",
  "-y"]]`. At the deadline the proxy is already stopped within its short bound; the stop then
  only ends what the harness left running.
- **26 Oct 2026, 0.7.1: a failed stop is no silent wait.** When an `after_exit` command fails,
  runs past its 15 s or cannot be run, the gateway may still hold the proxy's connections open.
  goalcup then stops the recording proxy within the same 2 s bound as at a deadline (open streams
  recorded `Interrupted`) instead of waiting the drain share and writes one line in `host.log`.
  Only if that stop actually cut a connection is the participant told, in one plain line after
  the stop, that goalcup could not stop the harness's background helper and stopped recording its
  open calls. A failed stop with nothing open (Hermes 0.19.0, or a helper the Linux sweep already
  ended) says nothing to the participant. The sender is not cut early as at a deadline: the
  harness has exited. What reached the proxy is sealed and uploaded as always.
  When every command succeeds, or a connector has none, nothing changes. The terminal is given
  back and `goalcup status` says the harness exited before the commands run, not after.

## D73. The push lines are never lost, and `continue` resumes a harness with no session file.

*26 Oct 2026, the 0.7.1 patch.* Amends D71 (how the push lines reach the agent) and D72 (the
Hermes continue clause). The start screen was the only place the push lines were said, and a
continue that opened a new conversation did not say them. Owner, 26 Oct 2026: Goal Cup writes no
file into the project folder (no `AGENTS.md` or `CLAUDE.md`), and the push lines reach the agent
only through the participant pasting them. Measured on 26 Oct 2026 (Mac, Hermes v0.22.5): `hermes
chat --continue` resumes the last session in a `HERMES_HOME` and exits 1 when there is none.

- **Delivery of the push lines.** For a run with a repository, `goalcup start` writes the lines
  of D71 (`prompt_block`) to `push-lines.txt` in the run's directory (`<cfg>/runs/<run_id>/`, mode
  0600) and says its path; copies them to the clipboard when a clipboard tool is there (`pbcopy`;
  `wl-copy` with a Wayland display, else `xclip -selection clipboard`; `clip.exe` under WSL),
  given a short list of the participant's variables, and says so only when the copy worked; a
  missing or failing tool never fails the start. `goalcup status` shows them for an open run.
  A `continue` shows (and copies) them again only while the run has recorded no model call
  (`Some(0)`): the one prompt may not have been sent, and it still starts with them. **Owner,
  26 Oct 2026: after the first prompt the participant types only "keep going", even when a
  `continue` opens a new conversation.** So a continue after recorded calls, resumed or not
  (`resume_failed` included), shows no block and says to type only "keep going". The agent's
  git setup survives a new conversation in the repository's `.git/config`. The file and
  `goalcup status` keep the lines for the participant's reference. A run started on 0.7.0 has
  no `push-lines.txt`, so its continue and `goalcup status` show none.
  The lines name the token file, never its value.
- **Not in the skill.** The goal-cup skill stays the same for every run and names no
  repository. A run-specific section was tried and dropped: it reaches only a connector with
  `[capture.home] skills_dir` (Codex and Claude Code), and Codex did not open the skill's body
  (measured), so it would not have carried the lines where they are needed.
- **The resume rule.** `state.json` keeps `model_calls`, the model calls recorded in the run so
  far (every part), local to the CLI like `no_model_calls`; the daemon and the control API
  (v12) are unchanged, so a running 0.7.0 daemon keeps working. At `continue`, a connector with
  a native row of `warn_missing = false` (Hermes) is launched with its `resume_args` when no
  session file exists, the earlier parts recorded a model call, and the home's conversation
  database (`state.db` or `state.db-wal` in the config home) was modified at or after the run's
  start. A part that resumed and exited non-zero within 10 s is recorded in `state.json`
  (`resume_failed`), and the next `continue` opens a new conversation instead of failing the
  same way; this holds for every connector. Every other connector keeps
  the file rule (D57's `has_native_session`). A run started on 0.7.0 has no count and keeps that
  rule. A continue says to type only "keep going" when the run has recorded model calls,
  whether it resumes or opens a new conversation. With none recorded (Claude Code writes its session file at startup, before any
  message), the prompt may not have been sent: it keeps the 0.7.0 sentence ("If you never sent
  your prompt, send it now") and shows and copies the push block. A run with no count (started
  on 0.7.0) keeps the 0.7.0 text on a resume; on a new conversation it says "If you never sent
  your prompt, send it now. Otherwise type only "keep going"", never "Type your one prompt".
- **Also in 0.7.1.** `goalcup setup` deletes a connector's `[launch_prep] ca_file` from the
  config home before it opens the harness, and says nothing: it only ever held a past run's CA,
  and Hermes falls back to the system's trust when the file `ssl_ca_cert` names is missing. A
  gateway left up from a run (D72) still needs `gateway stop`. `goalcup setup` and `goalcup
  doctor` warn of a private key in `~/.ssh` (the user database's home) that `ssh-keygen -y -P ""`
  opens, and note keys an SSH agent lists (`ssh-add -l`): local only, no connection, no signing,
  a warning and never a refusal (D71's planned warning).
- **Not in 0.7.1:** push lines in the skill or in any file in the project folder, and a post-run
  gateway stop.

## D74. The model host is the connector's default, or the one address the harness's own config names.

*28 Oct 2026, owner ruling in the Vercel Gateway session
([results](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/research/results/2026-10-vercel-gateway.md)); the
[spec](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-28-one-capture-system-spec.md), [plan](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-28-one-capture-system.md)
and [decision ledger](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-28-one-capture-system-ledger.md) hold the detail.* Measured on 28 Oct: Claude Code pointed at Vercel AI Gateway sent its model calls
through an opaque tunnel, 0 wire requests. Goal Cup Proxy picked its hosts three ways
(`providers.toml`, `[[capture.hosts]]`, D62's `model_host_from`), so every gateway was a special
case. One rule set now holds for every harness, with no vendor list. D1, D36 and D61 stand: Goal
Cup Proxy never sets a model base URL, never reads a key file and builds the harness environment
from nothing.

- **Defaults first.** A connector lists its default model hosts in its own `[[capture.hosts]]`
  (or `providers`). With `capture.model_host_from`, the one address the harness's own config
  names opens beside them for that segment: the default hosts and that address, never one
  instead of the other.
- **`via` and `absent`.** Two optional schema 1 fields on `capture.model_host_from`. `via` is a
  dotted key in the same file whose string value names one table; the `key` then has exactly one
  `*` part, replaced by that value. One indirection, never two, and the value must be a plain
  name. `absent` is `"refuse"` (the default, D62's rule) or `"defaults"`: a missing file, key or
  `via` value is then not an error, and the segment opens the connector's host rows only. A
  connector with `"defaults"` must list at least one host row. A value that is present is held to
  every D62 refusal (http, loopback, address literal, single label, Goal Cup host, sign-in host)
  under either setting, and so is a file that is there but cannot be read (a link, not a regular
  file, over 1 MiB, not UTF-8, or JSON or TOML its parser refuses): it may name a service, which
  would then pass unrecorded.
- **`env` is no longer a deny word.** Claude Code keeps its base URL at `env.ANTHROPIC_BASE_URL`
  in `settings.json`. Every other deny word stays, and `apikey` and `password` join them.
- **The shipped connectors.** Claude Code reads `env.ANTHROPIC_BASE_URL` in `settings.json` with
  `absent = "defaults"` and keeps `providers = ["anthropic"]`. Codex reads
  `model_providers.*.base_url` via `model_provider` in `config.toml` with `absent = "defaults"` and
  keeps `chatgpt.com`. Hermes keeps its field (`absent` stays `"refuse"`) and its `auth_hosts`
  as they were: setup probes every sign-in host, and a network that blocks one would fail setup.
  Amp is unchanged.
- **The chat file is optional.** A connector may declare zero or one `[[capture.native]]` row
  (schema 1, a widened bound). A run with none records the wire only and resumes as before.
- **Every sealed connection is listed.** Each completed or cut tunnel is noted as host, port,
  reason, start and end time, and bytes each way. The reasons are `sign_in`, `not_model_host`,
  `fail_open_no_sni`, `fail_open_sni_mismatch`, `fail_open_not_tls` and `fail_open_unparsed`. At
  finish the list is written to `tunnels-<entry_id>.jsonl` in the run's directory (format tag
  `goalcup-tunnels-v1`, at most 10,000 rows plus a dropped count, mode 0600), summed up on one
  line (`sealed hosts: <host>:<port> x<n> <KiB> KiB, …`) and sent with the seal as the optional
  `tunnels_jsonl` field, at most 8 MiB. The server keeps one per entry, create-only (the first
  list kept stays), as `traces/<event>/<run>/<entry>/tunnels.jsonl`. It is a side artifact:
  outside the v5 chain, and the v5 verifier never reads it.
- **Evidence labels.** The research summary (schema 5) labels each run in `analysis.evidence`:
  `wire_and_native`, `wire_only`, `wire_undecoded`, `native_only` or `none` ("native" is model
  activity in the session file, not the file alone). It gives the wall-clock range of decoded
  wire model requests in `analysis.cross_leg.wire_request_range`.
  In RULES every label counts except `none`, so OpenClaw `--local` (the chat in one process) is
  no longer banned.
- **`providers.toml` is frozen.** It keeps `anthropic` and `deepseek` (CONNECTOR-SCHEMA promise 6),
  and no row is added: no `vercel` row and no per-path hint in a host row.
- **The access token.** RULES says it in one sentence
  ([RULES](RULES.md)): it is forwarded unread and never written.

This supersedes D62's refusal of a missing value (it now holds only with `absent = "refuse"`), its
`env` deny word and its one-key form.

## D75. One goalcup process records everything, and the process that starts the harness is its watchdog.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) L5, R3, R3a and R3b); asked by
[PRD-02](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-02-recorder-core.md) and [PRD-00](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-00-index.md) done item 6.*

- One goalcup process holds the proxy, the session-file reader, the masker, the writer and the
  uploader. No producers, no shared queue, no failure budget.
- The `start` or `continue` process launches and ends the harness (D85) and is also the
  watchdog. Its only recording job is to restart a dead recorder at once, on the same port with
  the same CA. Beside that it holds the listen port, mints the run CA once per entry and runs the
  connector's helper stops. It never touches a recorded byte (default, PRD-00 question 9).
- Only a crash loop (3 crashes within 10 minutes, each within 60 s of its start) puts the recorder
  in null mode: it relays, records nothing and says so. It retries a normal boot after 30 s, 1
  minute, 2 minutes, then every 5 minutes, and never stops trying. The count resets once a
  recorder stays up 60 s.
- If the watchdog itself died, `goalcup recover` restarts only the recorder, on the same port
  with the same CA, and writes a gap for the time it was down. The harness never restarts. For
  that, the run CA key is kept in a 0600 file during the entry and removed at the seal.
- Core dumps are off, and a panic writes only file, line and fixed text. Every timer runs on boot
  time.

This supersedes D4 and D58.

## D76. The record format is GCR1, and the part file is the upload unit.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) L7, F1, F2, H8 and U1) and the
owner decisions of 29 Oct; asked by [PRD-01](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-01-record-format.md) and
[PRD-00](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-00-index.md) done item 6.*

- GCR1: binary framing, raw bytes, one stream per WebSocket direction, one link per flush, zstd
  with a 2^27 window written at record time. No reader for older formats.
- A session file's path is its ID. Session files are not compared byte for byte with the disk.
- The part file is the upload unit. A chunk goes every 5 minutes or when 16 MiB waits. Retry
  backoff resets when the server's offset moves and is capped short
  ([PRD-06](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-06-uploader-compression.md)). A local part file is pruned once the server
  confirms it.

This supersedes D53, D54 and D55, D2 where it asks for a byte-for-byte match with the disk, and
D64's backoff clause.

## D77. Counts are written counts.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) R6 and R7); asked by
[PRD-01](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-01-record-format.md) section 9 and [PRD-10](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-10-cli-participant.md).*

The participant, status, heartbeat and server see only counts of bytes already written, and how
long recording was off. A model request counts once its bytes are in the record. No screen claims
more than the written counts show. The heartbeat says `recording: failed` while recording is
off; mail about it is out of scope.

This supersedes no entry.

## D78. Every loss is a gap, and a full disk gets no special handling.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) R2, R4 and section 7) and the
owner decisions of 29 Oct; asked by the run 1 handover, items 1 to 4, and
[PRD-02](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-02-recorder-core.md) section 5.*

- Every loss is a gap with a start, an end, a reason and the lost bytes when known. No loss is
  silent.
- Load never turns recording off, and nothing counts failures while the recorder answers.
- A full disk gets no special handling. A write error ends the recorder and the watchdog restarts
  it (D75). After repeated failures it runs in null mode, status says recording is off, and the
  next good boot's `recorder_down` gap covers the time. The harness keeps working.

This supersedes D65 and D64's disk-watch clause, and narrows D9: its rule stands, and a gap now
also carries its end and the lost bytes.

## D79. No caps of our own.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) R5) and the owner decisions of
29 Oct; [VISION](../VISION.md), owner answers 2 and 3.*

No cap on streams, files, subagents, connections or a run's size. A kept limit guards a real cost
and names it where it is set (PRD-02 memory guards, PRD-07 section 5). A memory guard never stops
recording: past it, a gap is written and recording goes on.

This supersedes D57's file cap (`max_files`) and D74's row cap on the tunnel list. D58's limits
go with D75.

## D80. Masking happens before any byte reaches disk: option b, with a left word boundary.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) M1) and the owner decisions of
29 Oct (option b); asked by [PRD-05](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-05-masking.md).*

- Every secret rule stays. The URL password rule is added. The email rule and the Codex
  rate-limit rules go.
- A key needs a left word boundary (with `jwt`): a guarded rule is dropped when the byte before
  it is a letter, a digit or `_` (default, PRD-00 question 10). `-` joins that class only with
  the owner's yes.
- A masked byte becomes `*`, same length, with a MASK record. A fail-closed span is named and
  counted.
- The run's `GH_TOKEN` is masked by exact value, as today. Exact-value masking of the other
  sources in PRD-05 section 9, and widening the Stripe rule to test keys and webhook secrets, are
  built only with the owner's yes (default no, PRD-00 question 3). With a yes, this entry says so.
- What can still be recorded is in the [participant guide](PARTICIPANT-GUIDE.md).

This supersedes, in part, D14 (the evidence is a MASK record), D36 (the rule list), D60 (the
`<redacted:run_secret>` marker) and D41's key-fragment rule.

## D81. One host list for every harness.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) H1 to H5); asked by
[PRD-03](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-03-proxy.md) and [PRD-11](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-11-connectors-harnesses.md).*

- Shared model hosts (providers, gateways, cloud model services, vendor backends), hosts the
  participant registers and hosts the harness config names are decrypted and recorded. A gateway
  is one more host on the list.
- Every other connection is a tunnel recorded with host, bytes and times. A long or large tunnel
  to one host is flagged. Sign-in hosts are never decrypted.
- A client that pins or refuses the run CA falls back to a tunnel with a named gap. A harness that
  ignores `HTTPS_PROXY` or the run CA is never hacked around.
- A model server on loopback is not recorded and is named (`local_model`).
- The run CA is trusted only through the harness's own variables.

This supersedes D1's "hosts the connector declares" clause and, in part, D62 and D74 (their
per-connector host rules). D1's no-base-URL rule stands.

## D82. Harness tiers come from the test pad.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) T3 and T4); asked by
[PRD-12](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-12-test-pad.md).*

A harness is "verified on `<version>`", "not verified" with a reason, or "not supported".
`connectors/tiers.toml` is the one source. A tier says how well goalcup records a harness, not
whether a run is eligible (default, PRD-00 question 4).

This supersedes no entry; D23 stays retired.

## D83. Usage stats are read after upload.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) S2 and R8); asked by
[PRD-09](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-09-usage-research-stats.md).*

`goalcup-verify usage` reads the record and the harness's own session files and writes tokens,
models and calls per call, per subagent and per run. An organizer job stores them as JSON in R2.
Organizers see them (default, PRD-00 question 1). The recorder never parses for stats.

This supersedes D26 in part: no rule sets a token budget, as before; where and when usage is
worked out is this entry.

## D84. What goalcup 1.0 removes.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) L3, L6 and L7); asked by
[PRD-00](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-00-index.md) "Not in this build", [PRD-07](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-07-worker-server.md),
[PRD-10](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-10-cli-participant.md) and [PRD-13](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-13-cuts.md).*

- Removed: signing and receipts, pins, deny lists, the connector contract freeze, the termination
  proof, the control API, `goalcup login`, `doctor`, `mcp` and `--dev`. Also the research
  decoders except the model and usage parts PRD-09 keeps, the research scripts, the separate
  daemon (D75), disk-full handling (D78), legacy and test seams, and retired versions.
- One test-only build feature stays, never in a release build (default, PRD-00 question 12).
- No backward compatibility before Edition 01. The old crates are deleted in this build.
- Connectors are compiled in. `--connector` and `--hosts` load a file in practice and test runs
  only (default, PRD-00 question 4).
- The Worker refuses clients below `MIN_COMPETITION_VERSION` in every mode. In production it is
  set to `1.0.0` after the goalcup 1.0 release is published (default, PRD-00 question 5).

This supersedes D24, D30, D63 and D68, D16's receipt and, in part, D42 (the v5 freeze), D43 (pins
and `doctor`) and D70 (pins and `--dev`).

## D85. goalcup ends the harness only at the deadline, on `goalcup seal` and on the server's `stop`.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) L6); asked by
[PRD-02](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-02-recorder-core.md) section 8 and [PRD-10](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-10-cli-participant.md).*

SIGTERM goes to the harness tree, then SIGKILL after 10 s. `goalcup seal` refuses inside the
harness. There is no termination proof (default, PRD-00 question 2).

This supersedes D22 in part (the connector's grace and the termination proof). It does not change
D66.

## D86. `goalcup setup` writes the auto-update switch, and the no-prompt values after one question.

*30 Oct 2026, owner ledger ([OWNER-DECISIONS](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/OWNER-DECISIONS.md) H7 and H9); asked by
[PRD-10](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-10-cli-participant.md) and [PRD-11](https://github.com/agentcommunity/goal-cup-proxy/blob/archive/docs/plans/2026-10-30-v1.0/PRD-11-connectors-harnesses.md).*

`goalcup setup` always writes the connector's auto-update switch (`update_off`) into goalcup's
own isolated harness home. After one question it writes the no-prompt values there too, never into
app-wide config (default, PRD-00 question 2). If the owner answers no, the no-prompt clause is not
written and D67 stands for it.

*26 Nov 2026, owner ("not sure but yes"; audit finding G34).* The same yes covers a launch flag
as it covers a settings row: a connector's `no_prompts_args` (Gemini CLI, Crush, OpenCode 2) is
added by `goalcup start` and `continue` only when `setup.json` holds that yes for the harness. A
connector with nothing to switch off gets no question.

*10 Dec 2026 (pull request 445; no owner ruling).* Only a yes someone gave switches approval
prompts off: Enter, `y` or `yes`. `n` or `no` is no, any other answer is asked again, and the end of
input is no; `--yes` answers yes. A no writes and removes nothing: rows an earlier yes wrote stay in
the harness home, and only the launch flag follows the latest answer. goalcup 1.2.0 took every
answer but `n` as yes.

This supersedes D67.

## D87. Company networks are not supported.

*4 Nov 2026, owner (commit `35e2f2d7`: "participants rarely sit behind company proxies; goalcup
refuses a proxy network instead"). Written down on 29 Nov 2026, after audits raised it again
(G141; R12-3, R01-2, X4-2).*

- goalcup never sends its own traffic through a participant's proxy. `goalcup setup` and
  `goalcup start` refuse when `HTTPS_PROXY` or `ALL_PROXY` is set; `goalcup continue` does not check.
- The recording proxy trusts `webpki-roots` and the system's roots only. On a Mac those are
  Apple's built-in roots, not roots an admin or MDM added to the System keychain. The
  participant's `NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE` and `REQUESTS_CA_BUNDLE` are replaced for
  the run, not merged (D43).
- So TLS inspection and private certificate authorities count as a company network. *29 Nov 2026,
  owner:* `goalcup setup` and `goalcup start` make one TLS handshake to `api.anthropic.com` with the
  recording proxy's roots, and refuse when a certificate that names it does not chain to them. A
  test on such a laptop then fails instead of recording nothing. `goalcup continue` does not check,
  and a server trusted only through those variables is not checked. The
  [guide](PARTICIPANT-GUIDE.md#1-what-you-need) says so.
- To support them later, restore the reading of the roots the admin trusts in the System
  keychain from `dc4b1c42` and add the participant's own CA files; never trust every certificate
  in that keychain.

## D88. An install during a run applies from the next part.

*29 Nov 2026, owner (audit finding R21-3).*

`install.sh` has no run guard. Each part pins its binary, so an update changes nothing for the
part that is recording; it applies from the next `goalcup continue`. D70's guard kept a forced
update talking to the running daemon. D75 and D84 removed the daemon and its control API, so that
reason is gone. `--force` is still accepted and does nothing, for install lines from 1.x.

One double fault is accepted (owner, decision 11): if a cleaner empties `<cache>/goalcup/bin` during a
part and an update lands, the pin falls back to the installed path, so a restarted recorder can run the
new build under the old watchdog.

This supersedes D70's "Never update over a run".

## D89. The Worker switches to the cup event by itself.

*10 Dec 2026, owner ("the change should be scheduled not expected that I do by hand").*

Production files new competition runs under the dry-run event until the day before the start
window opens, then under the cup event. The switch is two `wrangler.toml` values, `NEXT_EVENT_ID` and
`NEXT_EVENT_FROM`: from that time on the Worker picks the cup event when a run opens. No pull request
and no deploy happens on the day. Before, it was a hand step, and a missed one refused every cup
start.

A step that must happen at a set time during the event is a value the deployed Worker already
holds, never a task for a person or an agent on the day. The start window does not move (D90),
so `NEXT_EVENT_FROM` stays ([Worker README](../server/worker/README.md#event_id-switch)).

*Superseded in part by D91: the switch happens the moment the start window opens, not the day before.*

## D90. The start window does not move.

*10 Dec 2026, owner ("we wont move the start window ... lock it").*

The start window opens 23 January 2027, 00:00 UTC and lasts 24 hours. [RULES](RULES.md#timeline) states
it as final. Three things hold it and agree: the `goalcup-cup-2026` row of the website's `events`
table (read on 10 Dec 2026: opens 23 January 2027 00:00 UTC, closes 24 January 2027 00:00 UTC, 168-hour
runs), the dry-run row's close at 22 January 2027 00:00 UTC, and the Worker's `NEXT_EVENT_FROM` (D89).
A change to any of them is a change to this entry first.

*Superseded in part by D91: the dry-run row closes, and `NEXT_EVENT_FROM` falls, at 23 January 2027
00:00 UTC, the moment the start window opens.*

## D91. The dry run ends when the start window opens.

*19 Dec 2026, owner ("why dead day? nope should alawyas work but only in the set deadline it's a real
run. ... let's not over complicate").*

The dry-run period ends at the moment the start window opens, 23 January 2027, 00:00 UTC. Before it,
a competition start is a dry run; inside the window it is the real run. So a competition start
always works before the window closes. With the switch the day before, every start on 22 January
was refused ("not open yet"). After the window closes nothing changes: new competition starts are
refused, practice runs always work.

This changes the time in D89 and the dry-run row's close named in D90. The start window itself does
not move. Three values must agree again: the Worker's `NEXT_EVENT_FROM`, the dry-run row's close in
the website's database, and the website's own constant.

Before 22 January 2027, 00:00 UTC, either change alone changes nothing. Both must be live by then:
with only one, every competition start on 22 January is refused (with only the new switch time, in
the words "after the start window you can only `goalcup continue` your run", which are wrong for
that day). No combination puts a run in the wrong event.

One clock decides: the Worker picks the event and sends the start time, and the database checks
that time against the row. A start at 22 January 23:59:59 is a dry run, one at 23 January 00:00:00
is the competition run. The approval page reads its own clock when it loads, so a page opened just
before the switch can say "dry run" for a start that becomes the competition run. `EVENT_NOTE` and
`NEXT_EVENT_NOTE` make the terminal say which it became.

