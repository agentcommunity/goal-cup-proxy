---
name: adding-a-capture-harness
description: Use when adding or supporting a CLI coding-agent harness in Goal Cup capture, writing a harness facts sheet under docs/harnesses/, writing connector data under connectors/, or writing the test pad data file for a harness.
---

# Adding a capture harness

Any harness can be added, not only the ones that ship. A harness is data: you write a few small
files, build goalcup from your checkout and run the test pad. You add no `.rs` file and no test.

## Which case is yours?

1. **A new version of a harness in [the table](../../docs/harnesses/README.md#the-harnesses).**
   Builds are recorded, never refused: if the sheet's facts still hold, change nothing. Else
   [update the sheet](../../docs/harnesses/README.md#how-to-update-one), and add a `[[versions]]` row
   where the connector needs other values ([how](../../docs/CONNECTOR-SCHEMA.md#harness-versions)).
   Then follow [the recipe](#the-recipe) from step 2, with that version installed.
2. **Your own agent loop.** No connector and no pull request: put it on your `PATH` as
   `homemade-agent` ([what it must do](../../docs/harnesses/homemade-cli.md)).
3. **A product not in the table.** Every file in [the checklist](#the-checklist), then
   [the recipe](#the-recipe).
4. **Facts only.** When a key fact is unknown, or the harness needs a rule the loader refuses
   ([Do I need a core change?](../../docs/HARNESS-ONBOARDING.md#do-i-need-a-core-change)), write only
   the facts sheet, with `Status: facts only`, and stop. That is a complete pull request. Never guess.

## Rules that never bend

- Never set a model base URL in a connector, and never write into a real harness home (`~/.claude`,
  `~/.codex`, ...). The pad file may hold a participant's provider and model settings: it is test
  data, and goalcup never reads it.
- Never put a key or token in the repository, argv, a log, a sheet, a PR or chat, and never open or
  print a key file. The pad takes a key name. Never commit `pad-out/` or `target/`.

## The checklist

- [ ] `docs/harnesses/<id>.md`, the facts sheet, from [the template](templates/harness-facts.md)
      ([rules](../../docs/harnesses/README.md#how-to-write-one)); cite each vendor page with its date.
- [ ] `connectors/<id>.toml`, one flat data file; copy a neighbour such as `hermes-cli.toml`. Every
      key and the rule that refuses it: [CONNECTOR-SCHEMA](../../docs/CONNECTOR-SCHEMA.md), where
      [`[usage]`](../../docs/CONNECTOR-SCHEMA.md#the-usage-table) says where the harness keeps its threads.
- [ ] `scripts/pad/harnesses/<id>.toml`, from [the template](templates/pad-harness.toml), and each
      config file it names.
- [ ] A line per `[[versions]]` row in `crates/goalcup/tests/fixtures/version-lines.tsv`, if any.
- [ ] A new model host in `connectors/model-hosts.toml`, and the vendor page naming it in the PR.
- [ ] Its row in [the harness table](../../docs/harnesses/README.md#the-harnesses) and in
      [What setup writes, per harness](../../docs/HARNESS-SETUP.md#what-setup-writes-per-harness).
- [ ] In the PR description: the pad's `row.json`, a link to the sheet, and the fast gate's last line.

## The recipe

You need Rust ([build](../../README.md#build)), Python 3.11 or later, `tmux`, `git` and the harness.
Work from the checkout's root.

1. **Pick the id**, the product's name plus `-cli`, and write the files. Core code never names a
   harness, so the gate fails (`rule_code`) when your id or `program` is a word core code uses
   (`agent`, `node`, `sh`), and (`native_safety`) when the id's first word is a word in
   `crates/goalcup/src/native/*.rs` (`continue-cli` fails on `continue`). Use the harness's longer
   alias (Cursor: `cursor-agent`), or say in the PR that it has none.
2. **Commit, then build.** The build holds your connector and the host list: after a change under
   `connectors/`, commit and build again. The pad runs only this build, and stops before launch without it.
   ```sh
   cargo build --release --locked -p goalcup -p goalcup-verify
   mkdir -p pad-out/build && cp target/release/goalcup target/release/goalcup-verify pad-out/build/
   git rev-parse HEAD > pad-out/build/commit
   ```
3. **Check offline**, before any pad run:
   ```sh
   GOALCUP_HOME=$(mktemp -d) GOALCUP_SERVER=off pad-out/build/goalcup setup --harness connectors/<id>.toml --yes
   python3 -m unittest scripts/pad/test_pad.py -k HarnessFiles
   cargo test --locked --no-fail-fast -p goalcup --test connector_builtin --test connector_versions --test rule_code --test native_safety
   ```
   The first loads your file with every [load check](../../docs/CONNECTOR-SCHEMA.md#load-checks) and
   writes its settings into a throwaway home. It prints `Ready.`, or names the file and the key it
   refuses; it reads the file each time, so fix and rerun with no rebuild. The second refuses a
   key the pad does not read. The third checks step 1's id rules and a `version-lines.tsv` line per row.
4. **Run the pad.** It calls the model with a real key or sign-in: an agent without one stops here
   and gives its human the run file. Copy `scripts/pad/runs/micro.toml` to `pad-out/<id>.toml`; set
   `harness = "<id>"`, `key = "<name>"` (from `scripts/pad/pad.toml` `[keys]`; the human writes the
   bare key to `~/.pad-keys/<name>`, mode 0600), `where = "here"`, `prompt = "smoke"` and
   `minutes = 10`. A harness that only signs in: sign it in once, in a terminal, with
   `GOALCUP_HOME=~/gc-signin/<id> pad-out/build/goalcup setup --harness <id>`; set `key = "none"`
   and `goalcup_home = "~/gc-signin/<id>"` in the run file, `key_kind = "signin"` in the pad file.
   Run `scripts/pad/pad pad-out/<id>.toml` and read the table and `report.txt` under
   `pad-out/<id>/`. A refused step's line ends with goalcup's own last line: fix what it names.
   The bar, with the server off: C1, C3 and C6 PASS; C4 says "no local check failed"; C2 PASS, or
   INCONCLUSIVE "no thread with a parent" when the harness has no subagents or the connector
   cannot link them (never FAIL); C5 PASS (a FAIL on `coverage.unattributed` means a `[usage]`
   table with `join = "thread"` whose thread is missing from some requests). The row stays
   INCONCLUSIVE, because C4 needs the server; that is expected.
5. **Hand it to your human, who opens the pull request** and states in it that they read the whole
   diff ([CONTRIBUTING](../../CONTRIBUTING.md#license-and-who-answers-for-a-pr)). If the harness keeps
   session files and the row says `local_log: none`, say so. A maintainer reruns the pad on staging
   with `mode = "full"` and `case = "all"`; a PASS gives the tier. The Edition 01 cutoff:
   [RULES](../../docs/RULES.md#timeline).
