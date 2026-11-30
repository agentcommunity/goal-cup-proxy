---
name: adding-a-capture-harness
description: Use when adding or supporting a CLI coding-agent harness in Goal Cup capture, writing a harness facts sheet under docs/harnesses/, writing connector data under connectors/, or writing the test pad data file for a harness.
---

# Adding a capture harness

For an agent adding or updating a CLI coding-agent harness. This file is the whole path: read nothing
else unless a row links it. A harness is data: a connector file, a facts sheet and a pad file. Shared
code does the work; you change code only in the cases under [When data is not enough](#when-data-is-not-enough).

## Which case is yours

| Case | Write | Start at |
|---|---|---|
| New build of a harness in [the table](../../docs/harnesses/README.md#the-harnesses), the sheet's facts hold | nothing: builds are recorded, never refused | done |
| New build, facts changed | sheet edit ([how](../../docs/harnesses/README.md#how-to-update-one)); a `[[versions]]` row and a `version-lines.tsv` line where keys differ ([how](../../docs/CONNECTOR-SCHEMA.md#harness-versions)) | [step 2](#the-recipe), that build installed |
| Your own agent loop | nothing in the repo: put it on `PATH` as `homemade-agent` | [`homemade-cli.md`](../../docs/harnesses/homemade-cli.md) |
| A product not in the table | every file in [the checklist](#the-checklist) | [step 1](#the-recipe) |
| Facts only: a key fact is unknown, the harness needs a core change, or prompts off still blocks a shell command or `git push` | the sheet only, `Status: facts only`, section 8 saying what blocks; link it from [Not on the list](../../docs/harnesses/README.md#not-on-the-list) | [step 3e](#the-recipe), then [step 6](#the-recipe); the PR says "facts only: <reason>" |

To check prompts off: run one turn with prompts off and watch a proposed shell command, or read the
harness's confirm code. Never guess a fact: write "unknown".

## Rules

- Never set a model base URL, and never write into a real harness home (`~/.claude`, `~/.codex`, ...).
  The pad file may hold provider and model settings: goalcup never reads it. [Hard rules](../../AGENTS.md#hard-rules).
- Never put a key or token in the repo, argv, a log, a sheet, a PR or chat. Never open or print a key
  file. The pad takes a key *name*. Never commit `pad-out/` or `target/`.
- Core code never names a harness: the id and `program` live only in connector data.

## Decide the connector keys

Find what your harness does (facts sheet section in brackets), set the key, leave the code alone. Types
and defaults: [the connector contract](../../docs/CONNECTOR-SCHEMA.md#the-connector-contract). Paths are
under `crates/goalcup/src/` unless they start with `crates/`. Guards are test targets under
`crates/goalcup/tests/`, unless they name a crate (`usage::hints`), a Python class (`HarnessFiles`) or a pad check.

| Your harness (sheet §) | Set | Example | Shared code | Guarded by |
|---|---|---|---|---|
| Runs as an executable (§2) | `id` = product + `-cli`, `name` (a plain name with no `(`: screens print "<name>'s session"), `program`, `checked` (no `v`); a renamed id in `old_ids` | `opencode-cli.toml` | `connector/mod.rs` | `connector_builtin`, `rule_code`, `native_safety`, `cli_commands` (`--help` lists every id) |
| Opens its chat with a subcommand (§1) | `args` (template `{workspace}` only) | `hermes-cli.toml` `["chat"]` | `connector/launch.rs` | `connector_builtin` |
| Reopens its latest session with a flag (§1) | `resume` | `hermes-cli.toml` | `connector/launch.rs` | `connector_launch` |
| A variable moves its config and sign-in (§5) | `home = { <VAR> = "{home}" }` | `copilot-cli.toml` | `connector/launch.rs` | `connector_launch` |
| No such variable, but it honours `XDG_CONFIG_HOME` and `XDG_DATA_HOME` on every OS (§3, §5) | `home = { XDG_CONFIG_HOME = "{home}/.config", XDG_DATA_HOME = "{home}/.local/share", XDG_STATE_HOME = "{home}/.local/state", XDG_CACHE_HOME = "{home}/.cache" }`; sheet §8: the agent's own tools read their XDG config there too (`git`'s `$XDG_CONFIG_HOME/git/config`, `gh`'s sign-in) | `crush-cli.toml` | `connector/launch.rs` | `connector_launch` |
| No such variable and no XDG (§5) | `home = { HOME = "{home}" }` plus the four XDG entries above; sheet §8: the agent's `git` finds no global config and `gh` no sign-in | `amp-cli.toml` | `connector/launch.rs` | `connector_launch` |
| Takes its key by login, key file or variable (§5) | nothing in the connector; the pad file's `key_route` | `scripts/pad/harnesses/hermes-cli.toml` | — | `HarnessFiles` |
| Keeps keys in files or a database (§5) | `secret_files`; a database entry ends in `*` | `hermes-cli.toml` | `connector/schema.rs` | `connector_builtin` |
| Has its own CA variable (§6) | `ca_env` | `codex-cli.toml` `CODEX_CA_CERTIFICATE` | `connector/launch.rs` | `connector_launch` |
| Ignores `SSL_CERT_FILE`, trusts a CA only per provider entry (§6) | `ca_settings` (maintainer review) | `hermes-cli.toml` | `connector/hints.rs` | `connector_hermes_rows`, `connector_launch` |
| Node 22.21+ or 24.5+, HTTP through built-in `fetch` or `http` (§6) | nothing: the code sets `NODE_USE_ENV_PROXY=1` ([why](../../docs/harnesses/homemade-cli.md#runtimes-that-miss-the-proxy-or-the-certificate)) | — | `connector/launch.rs` | `connector_launch` |
| Node older than that, or its own HTTP agent (axios, got, an `undici` dispatcher) (§6) | its proxy switch in `env`; none: facts only | — | — | pad C1 |
| Node, trusts its bundled CA store (§6) | nothing: the code sets `NODE_EXTRA_CA_CERTS` | — | `connector/launch.rs` | `connector_launch` |
| Needs a variable to use the proxy (name without `PROXY`, `BASE_URL`, `API_BASE`, `ENDPOINT`, `_HOST`), its sandbox off or its auto-update off (§6, §7) | `env` | `qwen-cli.toml` `QWEN_SANDBOX`, `copilot-cli.toml` `COPILOT_AUTO_UPDATE` | `connector/launch.rs` | `connector_launch`, `connector_no_model_address` |
| Its sandbox (re-runs the CLI without the proxy) is on unless a launch flag turns it off (§7) | the flag in `args` (`resume` is appended to `args`, so not again there) | `codex-cli.toml` `--no-daemon` (a daemon off; same pattern) | `connector/launch.rs` | `connector_launch` |
| Ignores the proxy, or pins certificates (§6) | nothing works: facts only; never work around it | — | — | pad C1 |
| Saves the provider URL in a config key (§6) | `host_hints = [{ file, key }]` | `copilot-cli.toml` | `connector/hints.rs` | `connector_hints` |
| Reads the provider URL from a variable (§6) | `hint_env` | `hermes-cli.toml` | `connector/hints.rs` | `connector_hints` |
| Calls one fixed model host not on the list (§6) | `connectors/model-hosts.toml` `provider`, `gateway` or `vendor`; the vendor page in the PR | — | `connector/hosts.rs` | `connector_hosts` |
| Calls telemetry, update or registry hosts (§6) | `connectors/model-hosts.toml` `expected` | — | `connector/hosts.rs` | `connector_hosts` |
| Has a telemetry-off variable (§6) | nothing: leave telemetry as the participant set it; its hosts go in `expected` | — | — | — |
| Has variables that beat the proxy, switch capture off or move config (§6) | `unset` | `hermes-cli.toml` | `connector/launch.rs` | `connector_launch` |
| Its config can set a proxy, CA or working folder (§3, §6) | `refuse_if_set = [{ file, keys }]` | `hermes-cli.toml` `.env` | `connector/hints.rs` | `connector_hints` |
| Updates itself unless a setting says no (§6) | `update_off` | `qwen-cli.toml` | `cli/setup.rs` | `cli_setup`, `connector_launch` |
| Asks before tools unless a setting / only a flag says no (§10) | `no_prompts` / `no_prompts_args` | `codex-cli.toml` / `gemini-cli.toml` | `cli/setup.rs`, `cli/mod.rs`, `connector/launch.rs` | `cli_setup`, `cli_start` |
| Runs a background daemon (§7) | `before`, `after` (args without the program) | `hermes-cli.toml` | `connector/mod.rs` | `connector_builtin` |
| Shows a first-run screen (§1) | `first_screen` | `hermes-cli.toml` | `cli/start.rs` | `cli_start` |
| Writes a JSONL file that grows (§4) | `native` row, `form` left out (`append`) | `copilot-cli.toml` | `native/tail.rs` | `native_tail`, `native_safety` |
| Rewrites a JSON file whole (§4) | `native` row, `form = "snapshot"` | `claude-code-cli.toml` `meta` | `native/snapshot.rs` | `native_snapshot` |
| Keeps sessions in SQLite (§4) | `native` row, `form = "final"`; never a database holding keys or a search index | `goose-cli.toml` | `native/` | `connector_builtin` |
| Writes a session format a reader already reads (§4) | `[usage] readers` | `hermes-cli.toml` | `crates/goalcup-verify/src/usage/hints.rs` | `usage::hints` |
| Sends a thread id in a request header | `[usage] thread`, `join = "thread"` | `crush-cli.toml` | `crates/goalcup-verify/src/usage/` | `usage::hints` |
| Keeps subagent parents in a session database | `[usage] thread_db` | `crush-cli.toml` | `crates/goalcup-verify/src/usage/sqlite.rs` | `usage::hints` |
| Needs other values on some builds | `[[versions]]` + a `version-lines.tsv` line | `opencode-cli.toml` | `connector/version.rs` | `connector_versions` |
| Carries a token in its own header or JSON field | `mask` row | `claude-code-cli.toml`, `amp-cli.toml` | `mask/rules.rs` | `mask_rules` |
| Should get the goal-cup skill | `skills_dir` | `codex-cli.toml` | `cli/skill.rs` | `cli_start` |
| Needs one line on the end screen | `end_note` | `hermes-cli.toml` | `cli/finish.rs` | `connector_hermes_rows` |

Readers that exist: [the usage table](../../docs/CONNECTOR-SCHEMA.md#the-usage-table). With no `[usage]`
table, usage comes from the wire only.

A path that differs per OS: one row per OS path, in each key that names it (`native`, `host_hints`,
`refuse_if_set`, `no_prompts`, `update_off`, `secret_files`); `warn_missing = false` on each `native` row, each `native` row with its own `name`.
Fill sheet §3 for macOS and Linux first; a macOS path you have not measured is "unknown": facts only.

## When data is not enough

A load check refuses a key the harness truly needs, or no row above fits. A session format no reader reads is
not such a case: write the `native` row and no `[usage]` table (usage comes from the wire). Only a harness
that needs a reader to pass [the bar](#the-bar) (C2 or C5) needs one. A core change is a maintainer's PR, not yours. Open an
issue naming the module and linking the facts sheet. Write no connector until it lands; ship the sheet as facts only.

| You need | Module | Test that changes with it | Record |
|---|---|---|---|
| A new session format read for usage | new `Reader` arm in `crates/goalcup-verify/src/usage/hints.rs`, parser in `usage/native.rs` (`yields_calls` has no `_` arm: it will not compile until you add one) | a new `crates/goalcup-verify/tests/check_<format>_*.rs`, `usage::hints` tests | a `docs/DECISIONS.md` entry |
| A wire API path `shape_of` does not know | `crates/goalcup-verify/src/usage/shapes.rs` | `crates/goalcup-verify/tests/check_legs.rs` | a `docs/DECISIONS.md` entry |
| A hint or refusal file format other than json, jsonc, toml, yaml, yml, `KEY=value` | `connector/hints.rs` (`read`) | `connector_hints` | a `docs/DECISIONS.md` entry |
| A settings format setup cannot write (it writes `.json`, `.toml`, `.yaml`, `.yml`) | `connector/launch.rs` (`write_row`) | `connector_launch` | a `docs/DECISIONS.md` entry |
| A secret shape | a line appended to `connectors/shapes.tsv` (code-owned) | `mask_rules` | the PR |
| A load check refuses a key the harness needs | `connector/schema.rs` (`check`) | `connector_builtin`, `connector_no_model_address` | a `docs/DECISIONS.md` entry |
| A new `native` form | `native/*` | `native_*` | a `docs/DECISIONS.md` entry |

## The checklist

- [ ] `docs/harnesses/<id>.md`, from [the template](templates/harness-facts.md)
      ([rules](../../docs/harnesses/README.md#how-to-write-one)); cite each vendor page with its date.
- [ ] `connectors/<id>.toml`: start from `copilot-cli.toml`, keep `id`, `name`, `program`, add `checked`,
      and add only the keys [the table](#decide-the-connector-keys) gives your harness. Delete every other key.
- [ ] `scripts/pad/harnesses/<id>.toml`, from [the template](templates/pad-harness.toml), and each config
      file it names under `scripts/pad/harnesses/direct/` or `gateway/`.
- [ ] A line per `[[versions]]` row in `crates/goalcup/tests/fixtures/version-lines.tsv`:
      `<id>`, tab, the build's `--version` first line, tab, the version it parses to.
- [ ] A new model host in `connectors/model-hosts.toml`, with the vendor page naming it in the PR.
- [ ] Its row in [the harness table](../../docs/harnesses/README.md#the-harnesses), in connector-id order.
      No `connectors/tiers.toml` line: a maintainer runs `scripts/pad/table` after the merge.
- [ ] In the PR description: a link to the sheet, step 3's output, and the pad's `row.json` or "no row".

## The recipe

You need Rust ([build](../../README.md#build)), Python 3.11 or later as `python3` (`python3 --version`), `tmux`, `git` and
the harness on `PATH`. Work from the checkout root. A command whose output differs: see [Failures](#failures).

1. **Pick the id and write the files.** The id is the product name plus `-cli`. Its first word is no
   word in `crates/goalcup/src/native/*.rs` (`continue-cli` fails on `continue`). The id and `program`
   are no word core code uses (`agent`, `node`, `sh`): use the harness's longer alias (Cursor:
   `cursor-agent`), or say in the PR that it has none. The id, the id without `-cli`, the `program`
   and each `old_ids` entry must name no other harness. Check: `grep -ilE '(^|[^[:alnum:]])<first word>([^[:alnum:]]|$)'
   crates/goalcup/src/native/*` prints nothing. Use the product's own name, not the vendor's (`droid-cli`, not `factory-cli`).
2. **Build.**
   ```sh
   cargo build --release --locked -p goalcup -p goalcup-verify
   mkdir -p pad-out/build && cp target/release/goalcup target/release/goalcup-verify pad-out/build/
   ```
   Expected: exit 0. The build holds `connectors/*.toml`: rebuild after each connector edit before a pad run.
3. **Check offline.** Each line runs on any machine; none needs a key.

   | # | Command | Expected |
   |---|---|---|
   | 3a | `GOALCUP_HOME=$(mktemp -d) GOALCUP_SERVER=off pad-out/build/goalcup setup --harness connectors/<id>.toml --yes` | exit 0, `Ready.` then the practice lines. It reads the file each run: fix and rerun, no rebuild |
   | 3b | `python3 -m unittest scripts/pad/test_pad.py -k HarnessFiles` | `OK` |
   | 3c | `cargo test --locked --no-fail-fast -p goalcup --test connector_builtin --test connector_versions --test rule_code --test native_safety --test connector_launch --test cli_commands` | `test result: ok.` for each of the 6 targets |
   | 3d | `cargo test --locked -p goalcup-verify --lib usage::hints` | `test result: ok.` (it runs `every_builtin_usage_table_parses`) |
   | 3e | `python3 scripts/check-links.py` | exit 0 |

   3a loads the file with every [load check](../../docs/CONNECTOR-SCHEMA.md#load-checks) and writes
   its settings into a throwaway home; it opens nothing. 3c and 3d read the files at their checklist
   paths, and 3d reads the connectors built into the test binary.
4. **Commit, rebuild, stamp.** `git commit`, step 2 again, then `git rev-parse HEAD > pad-out/build/commit`.
   Expected: `pad-out/build/commit` holds the 40-hex HEAD. The pad runs only `pad-out/build`.
5. **Run the pad.** It calls the model with a real key or sign-in. An agent without one stops here and
   gives its human the run file.
   ```sh
   cp scripts/pad/runs/micro.toml pad-out/<id>.toml
   # set: harness = "<id>", key = "<name>", where = "here", prompt = "smoke", minutes = 10
   python3 scripts/pad/pad pad-out/<id>.toml
   ```
   `<name>` is a key in `scripts/pad/pad.toml` `[keys]`; the human writes the bare key to
   `~/.pad-keys/<name>`, mode 0600. Expected: the step table, exit 3 (INCONCLUSIVE: C4 needs the
   server), and [the bar](#the-bar) met in `pad-out/<id>/direct/<stamp>-pad-<hex>/report.txt` (the newest
   folder; `row.json` is beside it). Exit 1 is a FAIL, exit 2 a usage error.
   To prove a `host_hints` or `hint_env` row: copy `connectors/model-hosts.toml` to `pad-out/<id>-hosts.toml`,
   delete the pad provider's host (the pad file's `model_host`) from it, and set `hosts = "pad-out/<id>-hosts.toml"`
   in the run file. C1 PASS then comes from the hint alone; a wrong hint prints
   C1 FAIL `<model_host> not decrypted in counts.hosts`.
   A harness that only signs in: sign it in once, in a terminal, with
   `GOALCUP_HOME=~/gc-signin/<id> pad-out/build/goalcup setup --harness <id>`; in the run file set
   `key = "none"` and `goalcup_home = "~/gc-signin/<id>"`.
6. **Hand it to your human, who opens the PR** and states that they read the whole diff
   ([CONTRIBUTING](../../CONTRIBUTING.md#license-and-who-answers-for-a-pr)). Paste 3a to 3e and
   `row.json`, or "no row" (no pad key: the connector can merge as `not verified`). If the harness keeps
   session files and the row says `local_log: none`, say so. CI runs [the fast gate](../../CONTRIBUTING.md#the-gate).

### The no-rebuild pad loop

For wire-only checks while you edit a connector, add `connector = "connectors/<id>.toml"` to the run
file. The pad then passes the file to `goalcup setup --harness` and `goalcup start --connector`, so a
connector edit needs no rebuild. `hosts = "<file>"` does the same for a host-list edit. Such a row is a
check row (`connector copy`), never a tier row. `[usage]` is read from the built-in connector only: check
C2 and C5 on a rebuilt build (steps 2 and 4).

## The bar

With the server off (`mode = "micro"`, `where = "here"`):

| Check | Proves | Needed |
|---|---|---|
| C1 | every model request is recorded | PASS |
| C2 | every subagent is linked to its parent | PASS, or INCONCLUSIVE `no thread with a parent` (no subagents, or the connector cannot link them); never FAIL |
| C3 | no secret is in the record | PASS |
| C4 | the server copy is whole | INCONCLUSIVE, saying `no local check failed` |
| C5 | usage is readable | PASS |
| C6 | the counts on screen are true | PASS |

The row stays INCONCLUSIVE: C4 needs the server. A maintainer's staging run gives the tier.

## Failures

Loader refusals print `<file>: <key>: <reason>` or `<file>: line <n>: <message>` (step 3a, `goalcup start`).

| Symptom (exact text) | Cause | Fix |
|---|---|---|
| `env.<NAME>: the connector sets a model address, which goalcup never does` | an `env` name holds `BASE_URL`, `API_BASE`, `ENDPOINT`, `_HOST` or `PROXY`, or a value holds `://` | remove it; a base URL: read it with `host_hints` or `hint_env`; a proxy switch whose name holds `PROXY`: facts only, an issue for a core change |
| `env.<NAME>: the code sets this variable; use home, ca_env or unset` | the code owns that variable, or `home`, `ca_env` or `unset` names it too | move it to `home`, `ca_env` or `unset` |
| `ca_env[<i>]: the code sets this variable; ca_env names the harness's own CA variable` | a code-owned CA or proxy variable | name the harness's own variable |
| `` home.<NAME>: must start with {home}, with no `.`, `..` or empty component `` | a `home` value outside `{home}` | point it under `{home}` |
| `home.<NAME>: the code sets this variable; home names the harness's own folder variables` | `home` names a variable the code sets (proxy, CA, `NODE_USE_ENV_PROXY`, ...) | delete it: the code sets it for every harness |
| `checked: must be a version such as 2.2.2` | `checked` holds a `v` or other text `--version` parsing drops | drop the `v` |
| `native[<i>].name: native row names are unique within a connector` | two `native` rows share a `name` | rename one row |
| `` native[<i>].root: must start with {home} or {workspace}, with no `.`, `..` or empty component `` | a `root` outside both templates | fix the root |
| `<key>: must start with {home}, or {workspace} for a file only read, ...` | a file path outside the templates, `..`, or a `*` before the last part | fix the path |
| `env.<NAME>: the only templates are {home} and {workspace}; ...` / `args[<i>]: the only template here is {workspace}; ...` | another `{word}`, or a path that leaves its root | use only those templates |
| `native[<i>]: reads a file secret_files names; a native row never reads a key file` | a `pattern` covers a key file | narrow `pattern` or `root` |
| `native[<i>].pattern: <reason>` | the reason is `empty pattern`, `absolute pattern`, `braces or a NUL byte`, ``trailing `**` ``, `empty component`, ``` `.` or `..` component ```, or ``` `**` glued to other text ``` | fix the pattern |
| `` line <n>: unknown field `<key>`, expected ... `` | a typo, or a key the loader does not know | check [the contract](../../docs/CONNECTOR-SCHEMA.md#the-connector-contract) |
| `checked: a [[versions]] row holds for it; checked names the base's build` | `checked` matches a row | set `checked` to the base build |
| `versions[<i>].match: must be a version spec such as 1.x, 0.22.6 or >=1.2,<2` | a bad `match` | fix the spec |
| `Your network sends traffic through a proxy (...)` or `Something on this computer or network inspects encrypted traffic, ...` after 3a loaded the file | a proxy variable is set, or TLS is inspected | run 3b to 3e here; say so in the PR |
| `<name> is not installed. Install it, then run the command again.` | `program` is not on `PATH` | install it, or fix `program` |
| `"<file>" sets <key>, ...` at `goalcup start` | a `refuse_if_set` row matched | delete that key from the harness config |
| `connector_versions`: `<id>: versions[<i>] (<spec>) is picked by no line of crates/goalcup/tests/fixtures/version-lines.tsv` | no fixture line | add the line ([the checklist](#the-checklist)) |
| `connector_builtin`: `` `<name>` is a name of <id> `` | the id, short id, `program` or an old id clashes | use a longer alias |
| `rule_code`: `harness and host names are connector data, not core code:` | a connector id, a `program` or a model host from `connectors/model-hosts.toml` is a word in a core string | use a longer alias, or say "no alias" in the PR |
| `native_safety`: `` <file> names `<word>` `` | the id's first word is a word in `native/*.rs` | use a longer alias |
| `every_builtin_usage_table_parses` fails | an unknown `[usage]` key or `reader`, `thread` or `parent` without `join`, or both `readers` and `thread_db` | fix the table |
| `pad: <file>: unknown key <key>` | a pad file key the pad does not read | check [the template](templates/pad-harness.toml) |
| `pad: no <binary> in <dir>: build it with ...` | no build in `pad-out/build` | step 2 and step 4 |
| `<id>: not verified: no key`, exit 3 | the pad file has `key_kind = "none"` or `not_verified` | nothing ran; set a real `key_kind` to run |
| `setup` line FAIL `goalcup setup exit <n>, ...: <last line>` | goalcup refused; its last line follows | fix what it names |
| C1 FAIL `listed_hosts_decrypted ...` | the model host is not listed or hinted | add `host_hints`, or the host to `model-hosts.toml` |
| C1 INCONCLUSIVE `the record holds fewer than 2 model calls and pinned tunnels` | the harness ignored the proxy, or the prompt never reached it | find its proxy switch (`env`); none: facts only |
| C2 FAIL | subagent links are wrong | check `[usage]` `parent` or `thread_db` |
| C3 FAIL | a secret is on disk | `secret_files`, a `mask` row, or a `shapes.tsv` line (core) |
| C4 FAIL `local checks failed: <ids>` | the verifier failed those checks on the local record | run `goalcup-verify check <run folder>` and fix what each named check says |
| C5 FAIL `coverage.unattributed <n>` | `join = "thread"`, and some requests lack the header | another `thread` header, or `join = "time"` |
| C6 FAIL `status.json mode <m>, not sealed` | the harness never quit, so the run never sealed | fix `exit_keys` (and `exit_pause` for a quit that asks to confirm) |
| C6 FAIL `a status sample showed <n> requests, final <m>` | the live count went down: a core counting bug, not the connector | report it with the run folder |
| row says `local_log: none` | the `native` root or pattern is wrong, or the `home` variable is not honoured | check sheet §3 and §5 |

## What needs a maintainer or the owner's Mac

| Proof | Needs | Machine |
|---|---|---|
| Steps 1 to 3 | Rust, Python 3.11, the harness on `PATH` | any Linux or macOS checkout |
| Step 5 (`where = "here"`, `mode = "micro"`, server off) | `tmux`, a key in `~/.pad-keys/<name>` or a signed-in home | the contributor's machine |
| Sandbox rows (`where = "sandbox"`), `cycle`, `full`, staging; the tier (`mode = "full"`, `case = "all"`) | sandbox credentials, `PAD_STAGING_URL`, a staging approval | a maintainer ([the pad](../../docs/OPERATING.md#test-runs-and-the-pad)) |
| Release rows for `claude-code-cli`, `codex-cli`, `hermes-cli` on `darwin-arm64`, the sign-in chain | the owner's sign-ins | the owner's Mac only ([release rows](../../docs/OPERATING.md#release-rows-on-the-mac)) |

Edition 01 cutoff: [RULES](../../docs/RULES.md#timeline).
