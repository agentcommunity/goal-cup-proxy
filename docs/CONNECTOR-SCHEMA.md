# Connector schema

For an agent writing or reviewing a connector: every key, the load checks and the variables the code
owns. The steps are in [the skill](../skills/adding-a-capture-harness/SKILL.md).

A harness is one data file, `connectors/<id>.toml`, and every harness goes through the same code. A new
connector is its TOML file alone; `crates/goalcup-format/build.rs` builds every `connectors/*.toml`
into both binaries, and the connector tests fail on an `id` that differs from the file name.
Tiers live in [`connectors/tiers.toml`](../connectors/tiers.toml), not in a connector.
The `start` event names the connector (`connector`, `connector_source`, `connector_sha256`)
and the host list's hash (`hosts_sha256`).

## The connector contract

The keys below are what a connector may set and rely on. `id`, `name` and `program` are required
and not empty; every other key is optional. An unknown key, at the top or in a row, is refused at
load. Templates: `{home}` is the harness's isolated home, `$GOALCUP_HOME/homes/<id>`; `{workspace}`
is the participant's project folder.

| Key | Type | Default | What it does |
|---|---|---|---|
| `id` | string `[a-z0-9-]{1,32}` | | The connector id: `goalcup start --harness <id>` |
| `name` | string `^[A-Za-z0-9][A-Za-z0-9 .+-]{0,39}$` | | Shown to the participant, and on the website through [`GET /v1/connectors`](UPLOAD-API.md#get-v1connectors-the-harness-list) (`server/worker/test/connectors.test.ts` holds the pattern) |
| `program` | string | | The executable, found on the participant's `PATH` |
| `old_ids` | string list | `[]` | Built-in ids this connector had before. `--harness`, `goalcup continue` and the usage reader take a run that names one as this connector |
| `checked` | string | none | The build these values were checked on, as `version` parsing reads it (`2.2.2`, no `v`). Named in the line printed when the version cannot be read on a connector with `[[versions]]` rows (no row may match it) |
| `versions` | list of rows | `[]` | Per-version overrides: [Harness versions](#harness-versions) |
| `args` | string list | `[]` | Arguments for `goalcup start`. Template `{workspace}` only: an argument with it is `{workspace}` or a path under it, alone or glued to a flag, as `--dir={workspace}/x` (the part before the template holds no `/`) |
| `resume` | string list | `[]` | Appended to `args` for `goalcup continue`. Template `{workspace}` only, as in `args` |
| `home` | map, variable to template | empty | Variables pointed into the isolated home; each value starts with `{home}`. The folders are created with mode 0700. Where it sets `HOME`, goalcup also writes `$HOME/.profile`, putting the handed `PATH` back after a login shell resets it: replaced only when goalcup wrote it, else kept |
| `env` | map, variable to string | empty | Fixed variables (auto-update switches, sandbox switches that would run the CLI again without the proxy, daemon modes), set after `home`; `{home}` and `{workspace}` are filled, and no folder is made (a `home` entry makes one). A value with a template is the template or a path under it, alone or glued to a flag, as in `args`. Other braces, such as an inline-JSON value, are passed as written |
| `ca_env` | string list | `[]` | The harness's own CA variables. Each is pointed at the run CA |
| `unset` | string list | `[]` | Participant variables removed before launch, for those that beat `HTTPS_PROXY`, switch capture off, or move config or data out of the home |
| `refuse_if_set` | list of `{file, keys}` | `[]` | A value at any of `keys` in `file` refuses the start, naming the file and key, never the value. `null`, `[]` and `{}` are unset; `false` and `""` are values (an empty proxy value turns the proxy off) |
| `host_hints` | list of `{file, key}` | `[]` | Config file keys whose `https` URL values add the host to the `config` list. A value at this computer or on a private network (a loopback, private or link-local address, a `localhost` name, or a name that resolves only here) gives a `local_model` note instead; any other string value adds nothing and is skipped |
| `hint_env` | string list | `[]` | Participant variables read as `host_hints` values are. Only the names listed |
| `secret_files` | string list | `[]` | The harness's own key files, a database that holds keys included (end it in `*`, so its `-wal` and `-shm` files are covered). The default build reads none of them for masking, and no `native` row may take one |
| `before`, `after` | list of string lists | `[]` | Arguments without the program: the watchdog runs `program` followed by each, before launch and after the harness exits |
| `native` | list of `{name, root, pattern, form, warn_missing}` | `form = "append"`, `warn_missing = true` | Session-file rows; `name` is unique in the connector. `root` starts with `{home}` or `{workspace}`; `pattern` is relative to it, `/`-separated, with no `.`, `..`, empty component, brace or NUL, and `**` only as a whole component. A pattern ending in `**` is refused. `form` is `append` (read as it grows), `snapshot` (read whole when it changes) or `final` (a database, copied as a set). `warn_missing = false` silences the "no session file yet" line for a row that may stay empty. The first row that matches a file reads it |
| `mask` | list of `{kind, json_field, value}` or `{kind, header_prefix}` | `[]` | Connector mask rules, one form per rule. `kind` matches `^[a-z][a-z0-9_]{0,47}$` and names every marker the rule writes. `json_field` matches `^[A-Za-z0-9_-]{1,64}$` and masks `"field": value`, with `value` either `string` (a non-empty string without escapes) or `scalar` (such a string, else a bare token such as a number). `header_prefix` matches `^[a-z][a-z0-9-]{0,63}$` and masks the value of every header whose name is the prefix followed by `[a-z0-9-]+` |
| `end_note` | string | none | One plain line the end screen shows for this harness, for example how its subagents are shown |
| `first_screen` | string | none | One line printed just before the harness opens: a first-run question to expect |
| `no_prompts` | list of `{file, key, value}` | `[]` | Settings `goalcup setup` writes into the isolated home after its one question, so the harness never stops to ask approval |
| `no_prompts_args` | string list | `[]` | For a harness whose only switch for approval prompts is a launch flag: the arguments `goalcup start` and `continue` append, after `args` and `resume`, when the participant said yes to setup's question. Template `{workspace}` only, as in `args`. A connector with no `no_prompts` row and no `no_prompts_args` gets no question |
| `update_off` | list of `{file, key, value}` | `[]` | A setting written with no question: an auto-update switch that exists only as a setting, or one that keeps the harness off the participant's editor (Gemini CLI's `ide.enabled`). Written into the isolated home again at every `goalcup start` and `continue`. Where an env switch exists, it goes in `env` |
| `ca_settings` | table `{file, entries, uses, add, key, value, fallback}` | none | Trust per model address, written at every `goalcup start` and `continue`, never by setup. Each `https` address in `file` (not local) gets `key = value` beside it: at each `entries` key (one `*` part for the entry; an entry already holding another CA value keeps it), and for each other address at a `uses` key on a new entry, `add` with its `*` as `goalcup-trust-<address>`. When `file` names no address, the new entries are for the `fallback` addresses: each `https` on a shared-list host (Hermes: its built-in routes). The participant's own addresses come first; `fallback` is used only when `file` names none. `value` is never an address |
| `skills_dir` | template | none | Where the goal-cup skill is installed, under `{home}`. Absent: no skill is installed |

A key is dotted (`env.HTTPS_PROXY`); in a hint or refusal key a part may hold `*`, matching any key
or list index. The last component of a hint or refusal `file` is a pattern: every regular file that
fits is read, a folder is skipped. Each is read by extension: `.json` and `.jsonc` as JSON with
comments and trailing commas, `.toml` as TOML, `.yaml` and `.yml` as block YAML, else as `KEY=value`
lines; a link, a file over 1 MiB or one that cannot be read or parsed is skipped. Settings rows
write `.json`, `.toml`, `.yaml` and `.yml` files only (`.jsonc` and `KEY=value` are not writable),
never through a link, keeping the other keys; there, as in `skills_dir`, a `*` is a literal name. `"true"` and `"false"` become the format's boolean, any other value a string. A row
not written is skipped, not a refusal. `goalcup setup --yes` writes the `update_off` and
`no_prompts` rows and opens nothing; with no terminal and no `--yes`, setup writes nothing and exits 1, naming both ways to run it.

## The usage table

`[usage]` says where a harness keeps its threads. The recorder accepts it and never reads it;
`goalcup-verify usage` does. Every key is optional. A built-in table with an unknown key or a
broken rule fails the gate; at run time it reads as none. A connector without the table is wire
only.

| Key | Type | What it says |
|---|---|---|
| `readers` | list of `{row, file, reader}` | The reader of a `native` row's files. `reader` is `codex-rollout`, `claude-transcript`, `claude-meta`, `hermes-task`, `hermes-manifest`, `gemini-chat`, `qwen-chat` or `kimi-wire`. The first row that fits wins, before `thread_db` |
| `thread` | string list | Where a wire request names its thread: a request header name (any case), or a `/`-led JSON pointer into a WebSocket `response.create`. The first key present wins |
| `parent` | string list | Where a wire request names its parent thread, as `thread` |
| `join` | `"thread"`, `"reply-id"` or `"time"` | How native calls join the wire: by the request's thread (`thread` must not be empty), by the reply's request id, or by time. Required once any other key is set. With `thread`, a native call takes a wire call of its own thread that ends from the thread's previous native call (for its first call, from the start), or from 120 s before when that is earlier, to 5 s after it, so a long tool wait still pairs; without a thread the span is 120 s before to 5 s after. A wire call with equal usage goes first |
| `thread_rpc` | bool | The WebSocket is a thread socket of JSON-RPC frames that report each model turn |
| `thread_db` | `{row, file, table, id, parent, xxh3}` | A session database copy read for parent links only: its table, id and parent columns, and whether the wire names a session by the xxh3-64 of its id. Not beside `readers` |

A `file` is a file name (no `/`) with at most one `*`. Rows are not checked against `native`, so a
row of an earlier build still reads. `usage` never varies by harness version: a release that
changes its thread headers gets a second `thread` entry.

A harness that writes a session format already read, or names its threads in request headers,
needs data only. A connector whose session format no reader reads ships without `[usage]` (wire only).
A new reader or a wire API path `goalcup-verify` does not read is a core PR: see "When data is not
enough" in [the skill](../skills/adding-a-capture-harness/SKILL.md). The verifier
reads `[usage]` from the built-in connector of that id, so a `--connector` file's table counts only
in a build that includes the file.

From [`connectors/crush-cli.toml`](../connectors/crush-cli.toml):

```toml
[usage]
thread = ["x-session-id"]
join = "thread"
thread_db = { row = "db", file = "crush.db*", table = "sessions", id = "id", parent = "parent_session_id", xxh3 = true }
```

## Harness versions

Goal Cup Proxy reads the harness version, records it and says one plain line. No version refuses
a start.

- Read: the first version-looking token of `<program> --version` (stdout, else stderr).
- Recorded: `harness_version` in the `start` event of every boot, a continue included (see
  [RECORD-FORMAT](RECORD-FORMAT.md)).
- Rules per version: `[[versions]]` rows over the base keys (table above). The first row whose
  `match` holds wins, so order rows most specific first. An unread version gets the base.
- A row has `match` (a version spec: `1.x`, `0.22.6`, `>=1.2,<2`), an optional `say` (printed at
  start, continue and setup, and recorded as a `note` event, `what = "version_note"`), and any of
  `args`, `resume`, `env`, `unset`, `host_hints`, `secret_files`, `no_prompts`, `no_prompts_args`,
  `update_off`, `native`, `first_screen`, `before`, `after`. A list or string replaces the base
  value, `env` merges key by key, `unset` only adds, `first_screen = ""` clears it. Any other key
  fails the load. The merged connector passes the same checks as the base.
- Each row needs one line in
  [`crates/goalcup/tests/fixtures/version-lines.tsv`](../crates/goalcup/tests/fixtures/version-lines.tsv):
  the connector id, a real build's `--version` first line that picks the row (the first row whose
  `match` holds for it), and the version read from it (`0.22.6`), tab-separated. The file is data,
  not a test; the gate fails until every row has its line.
- "Verified" is not a connector field. [`connectors/tiers.toml`](../connectors/tiers.toml) is
  written from pad rows, as (version, os) pairs under `builds`.

From [`connectors/opencode-cli.toml`](../connectors/opencode-cli.toml): the base is OpenCode 2
(`checked = "2.2.2"`); this row overrides the keys OpenCode 1 reads differently.

```toml
[[versions]]
match = "1.x"
args = []
no_prompts_args = []
no_prompts = [{ file = "{home}/.config/opencode/opencode.json", key = "permission", value = "allow" }]
```

## Load checks

Besides the table's types, patterns and templates, the loader checks these rules and nothing else.
A parse error names the file and the line; a rule error names the file and the key.

- **No model address.** goalcup never sets a model base URL. A connector is refused when an `env`
  name contains `BASE_URL`, `API_BASE`, `ENDPOINT`, `_HOST` or `PROXY` (any case), or when an
  `env`, `no_prompts` or `update_off` value, an `args`, `resume` or `no_prompts_args` item, or the
  `ca_settings` value, contains `://`. The one
  exception: a `ca_settings` `fallback` address names a shared-list host over `https`. This check runs first, so `HTTPS_PROXY`
  in `env` gets this error.
- **No variable the code owns.** An `env` name is none of the
  [variables the code owns](#variables-the-code-owns) and no `home`, `ca_env` or `unset` name
  (`env.<name>: the code sets this variable; use home, ca_env or unset`). A `ca_env` name is none of
  them and no `home` key. A `home` key is none of them but `HOME`.
- Paths stay inside: every component after the leading template is not empty, `.` or `..`, and holds
  no brace or NUL. A `refuse_if_set` or `host_hints` file and a `secret_files` entry start with
  `{home}` or `{workspace}`; a `no_prompts` or `update_off` file and `skills_dir` start with `{home}`,
  so nothing is written into the participant's project. Each may hold `*` only in its last component.
  The only templates are `{home}` and `{workspace}` (a `{word}` in braces): an `env` value or an
  `args`, `resume` or `no_prompts_args` item names no other, and from the first template it holds
  on is a path from it, as above, after a prefix with no `/` such as `--dir=`. Other braces are not
  templates.
- **No native row reads a key file.** A `native` row whose root and pattern take a `secret_files`
  entry (a `*` in it read as any name) is refused, in the base and in each `[[versions]]` row.

## Variables the code owns

The harness gets the environment of the terminal that ran `goalcup start` or `continue`, `PATH`
included, with these changes. No `env` or `ca_env` name is in this table, and no `home` key but
`HOME` ([load checks](#load-checks)).

| Variable | At launch |
|---|---|
| `HTTPS_PROXY`, `https_proxy` | Set: `http://127.0.0.1:<port>`, the recording proxy |
| `NO_PROXY`, `no_proxy` | Set: `127.0.0.1,localhost,::1` |
| `HTTP_PROXY`, `http_proxy`, `ALL_PROXY`, `all_proxy` | Removed, never set |
| `NODE_USE_ENV_PROXY` | Set: `1` |
| `GIT_TERMINAL_PROMPT` | Set: `0`. git never asks for a login in the terminal; an askpass program (`GIT_ASKPASS`, `core.askPass`, `SSH_ASKPASS`) still runs, and `ssh` still asks for a key passphrase or a new host key |
| `NODE_EXTRA_CA_CERTS` | Set: the run CA, `run-ca.pem` in the part's folder |
| `SSL_CERT_FILE`, `REQUESTS_CA_BUNDLE` | Set: `bundle.pem` in the part's folder, the run CA then the OS roots |
| `TMUX`, `TMUX_PANE` | Removed |
| `GOALCUP_TIME_LEFT_FILE` | Set by `start` and `continue`: the part's `upload.json`, read by `goalcup time-left` |
| `TMUX_TMPDIR` | Set by `start` and `continue`: `/tmp/goalcup-<entry>`, the part's own folder, mode 0700, so a `tmux` the harness starts runs its own server. Removed when that folder cannot be made or is not the participant's with mode 0700; the harness starts anyway |
| `HOME` | The participant's, unless the connector's `home` sets it |
| `SSL_CERT_DIR`, `CURL_CA_BUNDLE`, `NODE_TLS_REJECT_UNAUTHORIZED` | Never touched: a value the participant exported passes through |

The connector's own keys, in this order: `unset` names are removed with the ones above, then each
`home` key is set to its template, each `env` key to its value, and each `ca_env` name to the run CA.
One run holds a home's lock, `<home>.goalcup.lock`; a second start on the same home is refused.

## The host list

[`connectors/model-hosts.toml`](../connectors/model-hosts.toml) names the hosts decrypted and
recorded byte for byte for every harness; every other host is a tunnel. It has six arrays, each
optional, and no other key. `provider`, `gateway` and `vendor` hold the hosts, the array name being
each host's `kind`; `never` holds hosts never decrypted, whatever another list says; `pinned` holds
names or patterns of hosts known to pin their certificate, which marks a listed host pinned (a
`pinned` name in no other array is listed with kind `other`); `expected` holds non-model hosts a
harness or the agent's own tools open on purpose (telemetry, GitHub, package registries), tunnelled unrecorded and flagged as expected. goalcup's own server
(`agentcommunity.org` and its subdomains, any name holding `goalcup`, and the server a run uploads
to) is `never` in code. A pattern is an exact name, `*.a.b` (one or more labels before `a.b`), or one
`*` inside one label with at least two labels after it. A name outside `never` that fails the host
check refuses the file. The `start` event holds the lists and the file's hash.

The hosts in force come from `shared` (this file, or a `--hosts` file), `participant`
(`$GOALCUP_HOME/record-hosts.txt`, written by `goalcup setup --record-host`) and `config` (the
hints), the last two with kind `other`. `never` answers first, then the shared, participant and
config lists in that order; a host in none is a tunnel. One host check serves every source: the name
is lowercased; labels of 1 to 63 letters, digits or `-`, at most 253 characters, at least two labels,
no trailing dot, no IP literal or numeric spelling of an address, no `localhost` form, no backslash,
space or control byte, not goalcup's server. `participant` takes an exact name or one `*.` before at
least two labels, `config` exact names only. A participant line that fails is skipped; a `never`
host from the participant list or a hint is left out.

## Loading a file

`goalcup start` takes `--connector <file.toml>` and `--hosts <file.toml>`, with the same parser and
checks; the `start` event gives `connector_source = "file"`. Both flags are hidden from `--help` and
work only with `--practice` or `--test`: without one, the start refuses before anything is read.

`goalcup continue` takes no file flags. It runs the connector and host list files the run's
`server.json` names, the same files the first entry used, and refuses before any server call when
one cannot be read or the connector file does not hold that connector's id.

`continue` appends `resume` to `args` when the run's earlier entries wrote at least one model
request or session file. If the last entry was itself a resume whose harness exited non-zero within
30 seconds, it starts a new session instead.

## Example

An excerpt of [`connectors/copilot-cli.toml`](../connectors/copilot-cli.toml):

```toml
id = "copilot-cli"
name = "GitHub Copilot CLI"
program = "copilot"
home = { COPILOT_HOME = "{home}" }
env = { COPILOT_AUTO_UPDATE = "false" }
host_hints = [{ file = "{home}/providers.json", key = "providers.*.baseUrl" }]
native = [{ name = "sessions", root = "{home}/session-state", pattern = "**/events.jsonl" }]
no_prompts = [{ file = "{home}/settings.json", key = "defaultPermissionMode", value = "allow-all" }]
```
