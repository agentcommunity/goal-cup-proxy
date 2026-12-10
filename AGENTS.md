# Working in this repository

For every agent working in this repository. Find your task in the first table and read only what it names.

## Your task

| Your task | Read |
|---|---|
| Add or update a harness (connector, facts sheet, pad file) | [skills/adding-a-capture-harness/SKILL.md](skills/adding-a-capture-harness/SKILL.md), nothing else |
| Change core (`crates/goalcup`, `crates/goalcup-format`, `crates/goalcup-verify`) | [ARCHITECTURE](docs/ARCHITECTURE.md), then the module |
| Change the record format | [RECORD-FORMAT](docs/RECORD-FORMAT.md) |
| Change the server | [server/worker/README.md](server/worker/README.md#run-it-locally), [UPLOAD-API](docs/UPLOAD-API.md); `server/worker/sql/` changes in the website repo first |
| Change the test pad | [scripts/README.md](scripts/README.md#the-test-pad-scriptspad) |
| Read a run's record | [RECORD-FORMAT](docs/RECORD-FORMAT.md), `goalcup-verify check` |
| Release | [packaging/README.md](packaging/README.md), [OPERATING](docs/OPERATING.md#releasing) |
| Write or change a doc | [Writing docs](#writing-docs) |

Every task but adding a harness: the rest of this file and [VISION.md](VISION.md). The skill links the rules it needs.

This repository holds Goal Cup Proxy (`goalcup`), the recorder for Goal Cup runs. One process on the
participant's machine records every model request a coding agent's harness makes, through a loopback
proxy, plus the harness's own session files, and writes every loss as a gap with a start and an end.
It uploads the record while the run goes on. `goalcup-verify` checks a record and reads usage from
it later. Platforms, and what has been tested on each: [README](README.md#platforms). Open work is in
[TODO.md](TODO.md).

## The seven points

The seven points are in [VISION.md](VISION.md#the-seven-points). Every change is judged against them.

Less code is better. Cut before you add. Ready one week before the start window opens.

## Map

| Path | What it is |
|---|---|
| `crates/goalcup-format` | The record format (GCR1): records, links, part writer, reader, dump, and what both binaries share (`shared`, and `connectors`, built from `connectors/*.toml` by `build.rs`). No async, no TLS. Spec: [RECORD-FORMAT](docs/RECORD-FORMAT.md). |
| `crates/goalcup` | `goalcup`: the eight commands, the watchdog, the recorder process (proxy, session-file reader, masking, writer, uploader) and the connector loader. `connector/version.rs` parses harness versions and picks the `[[versions]]` row. |
| `crates/goalcup-verify` | `goalcup-verify`: `check`, `dump`, `secrets`, `usage`. Every judgement about the bytes lives here. |
| `connectors/` | One `<id>.toml` per harness, `model-hosts.toml` (the one host list) and `tiers.toml` (written by the test pad). Data: the connector files are compiled into both binaries by `crates/goalcup-format/build.rs`, the two list files into `goalcup`, `shapes.tsv` (the masker's shapes) into both. |
| `server/worker` | The upload server, a Cloudflare Worker. It stores bytes and interprets nothing. It switches from the dry-run event to the cup event by itself, at `NEXT_EVENT_FROM` in `wrangler.toml` ([EVENT_ID switch](server/worker/README.md#event_id-switch)). Deploys follow [OPERATING](docs/OPERATING.md#deploy): staging from `main` by an agent, production only on the owner's word. |
| `server/worker/sql/` | The Postgres functions the Worker calls (a copy of the website migration). Checked by `server/worker/scripts/check-sql.sh` in the gate when Postgres is installed. |
| `scripts/` | The gate, release, `fetch-run.sh`, the test pad (`scripts/pad/`) and its canary (`scripts/pad/canary`, new harness builds): [scripts/README.md](scripts/README.md). |
| `skills/` | `goal-cup` (copied into the harness home) and `adding-a-capture-harness` (contributors). |
| `docs/` | By reader: the [docs map](README.md#docs-map). Plans and history: the `archive` branch. |
| `packaging/` | Release packaging and `install.sh`. |

The dependency rule: the recorder never links the verifier, and the verifier never links the
recorder. They share only `goalcup-format`. No test guards this; the manifests are the only
check.

Core code, where no harness is named, is `crates/goalcup` and `crates/goalcup-format` (`rule_code`
scans both). The usage reader in `crates/goalcup-verify` names the session formats it reads and picks
one after the run by connector id.

## The gate

`sh scripts/gate.sh fast` before every merge, `full` before a release: [README](README.md#the-gate).

## Hard rules

- **Never set a model base URL on any harness.** The only wire path is the loopback recording proxy,
  reached through the harness's process-scoped `HTTPS_PROXY`. The test pad configures a
  harness the way a participant would (for example pointing it at DeepSeek or a gateway, in
  goalcup's isolated home); goalcup's own launch code never does. One exception: a connector's `ca_settings` trust entry names the real provider address, never the proxy.
- **Goal Cup Proxy records and never manages the agent.** No prompting, no auto "keep going", no
  finish tool. The participant types the prompt and may type only "keep going". One exception:
  the agent may ask `goalcup time-left` how much time is left (pull only, nothing is pushed). A full
  disk gets no special handling: the recorder restarts, then runs in null mode, and the harness
  keeps working.
- **No harness names in core code.** A harness is data (a connector) plus shared modules.
- **Never write into `~/.claude`, `~/.codex`, `~/.hermes` or any app-wide config.** Goal Cup Proxy
  makes isolated homes. A test that launches a harness uses a private `HOME`.
- **Never commit** anything under the repository root's `/pad-out/` or `/harnesses/`, any
  `target/`, a key, or a real run's record.
  A committed fixture is masked and reviewed by eye.
- **A release continues what an earlier one started.** From the cup release on
  ([RULES](docs/RULES.md#timeline)), a release must read every state file an earlier release wrote
  (`server.json`, `status.json`, `upload.json`, `setup.json`, `cursors.json`, `counts.jsonl`,
  `continue.json`): a field added to one is `Option` or `#[serde(default)]`, and no field is renamed
  or removed. `crates/goalcup/tests/state_1_2_0.rs` reads the cup release's files from
  `crates/goalcup/tests/fixtures/state-1.2.0/`. Never regenerate that folder: a release that adds a
  field adds its own folder and test. The Worker keeps answering every call such a release makes,
  and `goalcup-verify` keeps reading every record it wrote.
- **Record raw, interpret later.** The recorder captures bytes. The verifier and the usage reader
  judge them. Do not put rule logic in the recorder.

## Tests

One test per behaviour you add or change. Test the promise, not the shape: no golden snapshots of
internal structures, and no assertions on doc text or message wording unless the text is the
contract. Every behaviour that serves one of the seven points has a test, and that test is not
deleted while the point stands unless it is replaced in the same change by a test with the same name
prefix that asserts the same promise. Where they are:
[README](README.md#the-seven-points-and-their-tests).

`crates/goalcup/tests/rule_code.rs` lints the source of all three crates. An exception it lists that
excuses nothing fails as stale.

| Lint | Fails on |
|---|---|
| `one_system_no_harness_or_host_names_in_core` | a string in `crates/goalcup/src` or `crates/goalcup-format/src` that holds a connector id, `program` or model host |
| `a_set_of_three_or_more_variants_is_an_exhaustive_match` | `matches!` naming 3 or more variants of one enum: write a `match` |
| `no_pub_field_is_only_written` | a `pub` field no code reads |
| `a_secret_field_is_never_a_plain_string` | a field named for a secret, token, password or key that is a plain `String` |

## Done

1. `sh scripts/gate.sh fast` passes. `full` too before a release.
2. One reviewer reads each PR once.
3. `README.md` or the participant guide is updated if behaviour changed (a maintainer updates `TODO.md`). A connector PR
   adds its row (Harness, Connector, Status) to [the harness table](docs/harnesses/README.md#the-harnesses); versions live only in `connectors/tiers.toml`.

## Writing docs

Every reader of a doc in this repository is an agent. Apply these rules to every doc you write or change.

1. **Imperative, second person, present tense.** "Set `ca_env`.", not "A connector may set ...".
2. **One fact, one home.** Other files link its anchor. Never copy a list (the seven points, the
   variables the code owns, harness rows). Data the code holds (connector values, test names, pad
   keys) is not copied into prose: link the file.
3. **Tables before prose.** A choice is a table (trait to key). A procedure is numbered steps, each
   with its command and expected output. A paragraph is at most 3 lines.
4. **Exact paths, commands and error strings.** Every path in backticks, from the repository root.
   Every command runs as written from the root. Every failure is quoted as the program prints it.
   A code span `goalcup <word>` names one of the eight commands (`cli_commands` fails on any other).
5. **Say the expected output.** After each command: what success prints, and the exit codes.
6. **No history.** No dates, "owner ruled", "since", "used to", "no longer", "yet", D-numbers or
   PRD, seam or ledger references. A rule's reason is one clause. History lives in
   [DECISIONS](docs/DECISIONS.md) and the `archive` branch.
7. **No hedging.** "unknown" is a fact; "may", "should usually" and "slightly out of date" are not.
8. **Stable anchors.** A heading that other files link keeps its text; rename it only with every
   link in the same PR (`python3 scripts/check-links.py` finds a broken one).
9. **Name the reader in the first line.** "For an agent adding a harness." One reader per file.
10. **Plain short sentences**, with the terms of [ARCHITECTURE](docs/ARCHITECTURE.md#8-terms).

Rust edition 2024, stable toolchain (`rust-toolchain.toml`). Questions about rules or scope go to
the maintainer, Balazs Nemethi, not to a guess.
