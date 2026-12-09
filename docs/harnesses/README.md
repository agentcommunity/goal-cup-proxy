# Harness facts sheets

One public page per harness, `docs/harnesses/<connector-id>.md`. It says where that harness keeps
its sessions, config and logins on each OS, how it authenticates, and which hosts it calls.
Non-model hosts a harness opens are the `expected` array of `connectors/model-hosts.toml`.

A sheet alone is a complete contribution: status `facts only` says what to build.

## The harnesses

This is the one harness table; other pages link here and never copy it. Each Connector links to its
sheet. Each harness has one connector file, `connectors/<id>.toml`. Rows are in connector-id order: a new
one goes in its place, not at the end. Only the core three are verified, on macOS (Apple silicon), by pad rows; every other harness is
recorded on the same path but unproven. Versions, tiers and the reason for each are in
[`connectors/tiers.toml`](../../connectors/tiers.toml), the one home for them;
[`scripts/pad/rows/PAD-RESULTS.md`](../../scripts/pad/rows/PAD-RESULTS.md) shows them with each case, and
`goalcup start` prints yours. What a harness reaches, where it keeps sessions and what goalcup cannot
record or stop: the sheet (section 8 holds the limits).

| Harness | Connector | Status |
|---|---|---|
| Amp | [`amp-cli`](amp-cli.md) | recorded, unproven |
| Claude Code | [`claude-code-cli`](claude-code-cli.md) | verified on macOS (Apple silicon) by pad rows |
| Cline CLI | [`cline-cli`](cline-cli.md) | recorded, unproven |
| Codex | [`codex-cli`](codex-cli.md) | verified on macOS (Apple silicon) by pad rows |
| GitHub Copilot CLI | [`copilot-cli`](copilot-cli.md) | recorded, unproven |
| Crush | [`crush-cli`](crush-cli.md) | recorded, unproven |
| Factory Droid | [`droid-cli`](droid-cli.md) | recorded, unproven |
| Gemini CLI | [`gemini-cli`](gemini-cli.md) | recorded, unproven |
| Goose | [`goose-cli`](goose-cli.md) | recorded, unproven |
| Hermes | [`hermes-cli`](hermes-cli.md) | verified on macOS (Apple silicon) by pad rows |
| homemade-agent | [`homemade-cli`](homemade-cli.md) | your own loop, recorded on the same path |
| Kilo CLI | [`kilo-cli`](kilo-cli.md) | recorded, unproven |
| Kimi Code | [`kimi-code-cli`](kimi-code-cli.md) | recorded, unproven |
| OpenClaw | [`openclaw-cli`](openclaw-cli.md) | recorded, unproven |
| OpenCode | [`opencode-cli`](opencode-cli.md) | recorded, unproven |
| Qwen Code | [`qwen-cli`](qwen-cli.md) | recorded, unproven |

## Not on the list

- **Your own agent loop**, one you wrote yourself, needs no connector of its own. Put it on your
  `PATH` as `homemade-agent` and use `--harness homemade`: [what it must do](homemade-cli.md).
- **A product not in the table** (for example Cursor CLI or Aider) is not in this build, and a run
  with it does not count. It joins with its own connector
  ([the skill](../../skills/adding-a-capture-harness/SKILL.md)), or ask for it with a
  [harness request](https://github.com/agentcommunity/goal-cup-proxy/issues/new?template=harness_request.yml).
  A connector reaches participants only in a release, and counts for Edition 01 only if it is
  merged before the cup release tag (see [RULES](../RULES.md#timeline)). A `facts only` sheet is
  linked from this line, not added to the table.
- **Desktop and IDE agents** (Cursor, Windsurf, Zed, VS Code agent mode) are not supported; a
  vendor's terminal CLI is a CLI harness. Cloud agents are not eligible ([RULES](../RULES.md#harness-support)).

## What is public

Everything in a sheet is public. A sheet holds facts from your documentation, or that anyone can
measure on an installed copy: paths, variable names, file formats, host names, exit codes. It
never holds a secret, token, key, account name or personal path. Write `$HOME` and `%APPDATA%`. To
keep a fact private, leave it out, say so on the "Public disclosure" line, and email it to
goalcup@agentcommunity.org.

## How to write one

Copy [the template](../../skills/adding-a-capture-harness/templates/harness-facts.md) to
`docs/harnesses/<connector-id>.md`. Keep its headings and order, so every sheet reads the same.
Replace each one-line prompt with facts. Every fact has a source: a link to your docs, "measured
on version X", or "unknown". Write "unknown" rather than guess. "Same as macOS" is fine when true.

The `Status:` line takes one of three values:

- **shipped connector**: `connectors/<id>.toml` is on main, or the same PR adds it.
- **core ready, connector pending**: no loader rule
  ([load checks](../CONNECTOR-SCHEMA.md#load-checks)) needs a core change, but no connector exists yet.
- **facts only**: Goal Cup Proxy needs a core change first, a key fact is unknown, or the harness
  with its prompts off still blocks something a run needs (shell commands, `git push`; section 8
  says what; for that last one a maintainer decides in the PR whether it can take part).

Section 8, "Things Goal Cup cannot isolate", lives only in the sheet. A connector PR links the
sheet in its description and does not repeat it.

## How to update one

When a release changes something a sheet says (a path, a variable, the session format, an auth
flow, a host), open a PR that edits the sheet and updates "Last checked".
If the harness has a connector, change it in the same PR:
[the skill](../../skills/adding-a-capture-harness/SKILL.md#which-case-is-yours), case "New build, facts changed". A new build of a known harness needs no
connector change when the sheet's facts still hold: builds are recorded, never refused
([Harness versions](../CONNECTOR-SCHEMA.md#harness-versions)).
