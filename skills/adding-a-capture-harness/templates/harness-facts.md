# <Harness name> harness facts

Connector id: `<id>` · Facts for version: `<x.y.z>` · Written by: <name/team> · Last checked: YYYY-MM-DD
Public disclosure: <yes / partly — say what is withheld>
Status: <shipped connector | core ready, connector pending | facts only>

<!-- For an agent writing a facts sheet. Delete this comment when you fill the sheet. Worked example:
docs/harnesses/codex-cli.md. Status: one of the three in docs/harnesses/README.md#how-to-write-one, which holds the
rules. Each section ends with the connector keys its facts decide (the skill's "Decide the connector keys" table).
Section 8 lives only in this sheet: the PR description links the sheet, it does not repeat it. -->

## 1. Run one prompt, in chat mode first
Chat mode is the only mode: the command that opens the harness's chat in a terminal (no
argument is best), how the participant types the prompt, how to quit, and the flag that reopens
the most recent session. A harness with no chat mode in a terminal cannot be captured: say so here
and set `Status: facts only`. One that answers once and waits fits: after the prompt the participant
may type "keep going" (docs/RULES.md).
First-run screens (sign-in, trust folder, telemetry) and the keys that answer them.
→ `args`, `resume`, `first_screen`; pad file `pre_keys`

## 2. Install and record a version
How to install a given version; where the binary lands; how to print the version.
→ `program`, `checked`, `[[versions]]`; pad file `version`, `version_cmd`, `install`

## 3. Where it keeps things, per OS
| | macOS | Linux | Windows |
|---|---|---|---|
| Config dir | | | |
| Session / transcript store | | | |
| Logs / cache | | | |
| Env vars that move these | | | |
Write "unknown" rather than guess; "same as macOS" is fine when true. A path that differs per OS
becomes one connector row per OS path (the skill's rule below its key table).
Does a saved workspace or `cwd` setting beat the folder the harness starts in? Its file and keys
become the connector's `refuse_if_set` rows.
→ `home`, `native` roots, `refuse_if_set`

## 4. Session format and identity
File type (JSONL / SQLite / other), one file per session or shared, how a session id is formed, and
where the id first appears (stdout init event, stderr line, file name, preassigned flag).
→ `native` (`pattern`, `form`), `[usage]`

## 5. Auth
Subscription login vs API key; env var names; where credentials are stored per OS; any file derived
from the key (fingerprints, owner files). Say how the key reaches the harness: a login or a key
file in its config home, or an environment variable the participant exports; all three fit. Say yes
or no: does the harness have a variable that moves its config and login (like `CODEX_HOME`)? Yes:
the connector shares that config home. No: say whether it honours `XDG_CONFIG_HOME` and
`XDG_DATA_HOME` on every OS; the skill's key table gives the `home` map for each answer.
→ `home`, `secret_files`; pad file `key_route`, `login`, `key_file`, `key_line`, `key_env`

## 6. Network
First, the CA variable the harness honours, with its source or measurement, and whether it adds to the
harness's roots or replaces them. goalcup always sets `NODE_EXTRA_CA_CERTS` (the run CA alone) and
`SSL_CERT_FILE` and `REQUESTS_CA_BUNDLE` (OS roots plus the run CA); a harness's own variable goes in the
connector's `ca_env` (pointed at the run CA alone). Then where
the harness saves the model service the participant picks: the config file (relative to its
config home) and the key that holds the service's URL, with a source or a measurement, and
whether a switch inside a session (a `/model` command) rewrites it. That is
the connector's `host_hints` row, and no provider list is needed. Only for a harness that can
reach one fixed service: its host, and whether `connectors/model-hosts.toml` lists it. Say yes or no: does it honour `HTTPS_PROXY` on its own? goalcup always sets
`NODE_USE_ENV_PROXY=1` for Node; any other switch a harness needs goes in the connector's `env`. Without a
working proxy path the run records no model traffic. Telemetry and update hosts, and the switch that
turns the update check off ("none" is a fact too); SSE / WebSocket? Any base-URL override variables (Goal
Cup never sets them).
Which environment variables switch session files or capture off, or move config out of the home? Each
becomes an `unset` row.
→ `ca_env`, `ca_settings`, `host_hints`, `hint_env`, `env`, `unset`, `update_off`, `refuse_if_set`;
`connectors/model-hosts.toml`

## 7. Process model
Subprocesses, tools, subagents; what happens on SIGTERM / Ctrl-C; exit codes.
Does a sandbox or container mode run the CLI again, without the proxy? Which variable or launch flag
turns it off (a variable: the connector's `env`; a flag: `args`)?
→ `env`, `before`, `after`, `[usage]` (`thread`, `parent`, `thread_db`)

## 8. Things Goal Cup cannot isolate
Machine-wide or managed settings, server-side state, anything outside a per-run HOME.

## 9. Quirks and open questions

## 10. Run without permission prompts
The setting in the harness's own config that stops its permission prompts, the file and key it
lives in, and the values that mean so (source or measurement). It becomes
the connector's top-level `no_prompts`, or `no_prompts_args` when the only switch is a launch flag
(docs/CONNECTOR-SCHEMA.md). `goalcup setup` writes `no_prompts` into the isolated home after its one
question; `goalcup start` and `continue` add `no_prompts_args` after a yes. "None needed" is a fact too: say how you know.
If the harness still blocks something a run needs with its prompts off (a shell command, `git push`),
say what in section 8 and set `Status: facts only`. To check, run one turn with prompts off and watch
a proposed shell command, or read the harness's confirm code.
→ `no_prompts`, `no_prompts_args`

## Pad result

The tier, the tested version and the runs are in `connectors/tiers.toml` and `scripts/pad/rows/PAD-RESULTS.md`; this sheet does not copy them.
