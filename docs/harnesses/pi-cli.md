# Pi harness facts

Connector id: `pi-cli` · Facts for version: `1.7.0` · Written by: a contributor's coding agent (Claude Code) · Last checked: 2026-11-27
Public disclosure: yes. Facts come from Pi's public docs, the published npm package, the installer script and runs of 1.7.0 on Linux. No keys, tokens, account names or personal paths are included.
Status: shipped connector ([`connectors/pi-cli.toml`](../../connectors/pi-cli.toml))

Source words: "docs" is [the coding-agent docs](https://github.com/earendil-works/pi/tree/main/packages/coding-agent/docs) as read on 2026-11-27; "package" is `@earendil-works/pi-coding-agent` 1.7.0 and its `pi-ai` dependency from npm; "measured" is 1.7.0 on Linux x86_64 with Node 26.13.1, under goalcup 1.1.3 with the server off and a made-up DeepSeek key, on 2026-11-27, so every model call was refused with HTTP 401 and no tool call ran from a model reply; "unknown" is not measured or read.

## 1. Run one prompt, in chat mode first

`pi` with no argument opens the chat. Type the prompt and press Enter; `/quit` exits (measured, exit code 0). Ctrl-D on an empty editor, or Ctrl-C twice, also exits ([keybindings](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/keybindings.md)). `pi --continue` (`-c`) reopens the most recent session of the current folder ([CLI](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/cli.md); measured through `goalcup continue`).

## 2. Install and record a version

- `npm install -g --ignore-scripts @earendil-works/pi-coding-agent@1.7.0` ([quickstart](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/quickstart.md)). It needs Node 22.19 or newer.
- The vendor also offers `curl -fsSL https://pi.dev/install.sh | sh` (and a PowerShell script); the shell script installs the npm package (script read 2026-11-27, not run).
- `pi --version` prints `1.7.0` (measured).
- `@mariozechner/pi-coding-agent` is the earlier package name, deprecated at 0.73.1 ([registry](https://registry.npmjs.org/@mariozechner/pi-coding-agent/latest)). It was not run.

## 3. Where it keeps things, per OS

| | macOS | Linux | Windows |
|---|---|---|---|
| Config dir | `~/.pi/agent` (docs) | `~/.pi/agent` (docs) | `~/.pi/agent` (docs) |
| Session / transcript store | `<config dir>/sessions/--<path>--/` (docs) | same (docs) | same (docs) |
| Logs / cache | unknown | downloaded `fd` in `<config dir>/bin` (measured) | unknown |
| Env vars that move these | `PI_CODING_AGENT_DIR`, `PI_CODING_AGENT_SESSION_DIR` | same | same |

`PI_CODING_AGENT_SESSION_DIR` and `--session-dir` override the `sessionDir` setting ([sessions](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/sessions.md)). The connector sets both variables, so sessions land flat in `{home}/sessions`, also when a project's `.pi/settings.json` names another folder (measured).

## 4. Session format and identity

- JSONL, one file per session, named `<timestamp>_<session-id>.jsonl`; the id is a UUID unless `--session-id` gives one. The first line is `{"type":"session","version":3,"id":...,"cwd":...}` and entries form a tree by `id` and `parentId` ([session format](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/session-format.md)).
- The file is created once the session holds a conversation, then appended to (package, `dist/core/session-manager.js`). The connector reads `**/*.jsonl` as it grows.
- The id appears in the resume command Pi prints on exit (measured).
- goalcup has no reader for this format, so the connector has no `[usage]` table: no per-thread usage and no local log check.
- On the wire a session is named only for some providers: `x-session-id` (OpenRouter), `session-id` (OpenAI Codex and the OpenAI Responses API), and others when a model's `compat.sendSessionAffinityHeaders` is set ([models configuration](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/models-configuration.md); package). No parent header was found.

## 5. Auth

- `/login` (or `pi auth login <provider>`) saves an API key or an OAuth token in `<config dir>/auth.json`; provider variables such as `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `DEEPSEEK_API_KEY` and `AI_GATEWAY_API_KEY` also work ([providers](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/providers.md)). An API-key entry is `{"<provider>": {"type": "api_key", "key": "..."}}` (docs; measured for `deepseek`).
- Keys can also sit in `models.json` (`apiKey`, `headers`), MCP headers in `mcp.json`, and MCP OAuth tokens in `mcp-auth.json` ([MCP](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/mcp.md)). The connector lists all four as secret files.
- A variable that moves config and login together: yes, `PI_CODING_AGENT_DIR`. The connector sets it, so a sign-in made during `goalcup setup` stays in the isolated home.
- Sign-in hosts in the package: `claude.ai`, `platform.claude.com`, `auth.openai.com`, `auth.x.ai` and `auth.kimi.com` are on the list of hosts never decrypted; `github.com`, `api.github.com`, `auth.meta.com` and `api.meta.ai` are on no decrypted list. OpenRouter's key exchange is on `openrouter.ai`, which is decrypted: a `/login openrouter` typed during a run is recorded, with an `sk-` key hidden by its shape. None of these sign-ins was run.

## 6. Network

- CA: Pi runs on Node and honoured the run CA with no variable of its own; `api.deepseek.com` was decrypted (measured). Which of the variables goalcup sets it relied on was not separated; Node adds `NODE_EXTRA_CA_CERTS` to its roots. The connector has no `ca_env`.
- Proxy: yes, `HTTPS_PROXY`, through undici's `EnvHttpProxyAgent` (package, `dist/core/http-dispatcher.js`; measured). The `httpProxy` setting fills `HTTP_PROXY` and `HTTPS_PROXY` only when unset, so the run's proxy wins (package).
- A credential's `env` object in `auth.json` beats the process environment for that provider ([providers](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/providers.md)), and the Bedrock client picks its proxy from it (package, `pi-ai` `dist/api/bedrock-converse-stream.js`). goalcup refuses a start when it holds `HTTPS_PROXY`, `ALL_PROXY` or `NO_PROXY` in either case, naming the file and key (refusal measured for `HTTPS_PROXY`; the Bedrock route was not run).
- Model addresses: `providers.<id>.baseUrl` and `providers.<id>.models[].baseUrl` in `models.json` ([models configuration](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/models-configuration.md); both hinted, measured), `AZURE_OPENAI_BASE_URL` and the llama.cpp `LLAMA_BASE_URL`, from the environment or a credential's `env` (hinted, not run). A host added by `/login` or an edit during a run is picked up at the next `goalcup continue`.
- Built-in providers whose hosts are not on `connectors/model-hosts.toml`, so their calls are tunnelled unrecorded unless added with `goalcup setup --record-host <host>` (package catalog, 2026-11-27): `radius.pi.dev` (Radius), `api.cloudflare.com` (Workers AI), `api.meta.ai`, `api.ant-ling.com`, `api.typesafe.ai`, `api.xiaomimimo.com` and `token-plan-{ams,cn,sgp}.xiaomimimo.com`. An Azure resource on `cognitiveservices.azure.com` is hinted only when it is named in one of the places above.
- Other calls: `pi.dev` for the version check and the model catalog refresh, and GitHub for the `fd` download on first start (measured as tunnels: `pi.dev`, `github.com`, `release-assets.githubusercontent.com`). `PI_SKIP_VERSION_CHECK` stops only the version check; `PI_OFFLINE` stops both ([environment](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/environment-variables.md)). `/bug` and `/share` upload the session elsewhere when typed.
- SSE or WebSocket: the `transport` setting is `auto` by default ([settings](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/settings.md)). The DeepSeek call was HTTP/1.1 (measured). The OpenAI Codex WebSocket route was not run.

## 7. Process model

- The agent runs in the `pi` process. Its tools run commands as child processes with the same environment.
- Pi has no built-in subagents ([README](https://github.com/earendil-works/pi/tree/main/packages/coding-agent)). Extensions add them; the shipped `examples/extensions/subagent` starts `pi --mode json -p --no-session` child processes, so those leave no session file.
- A child `pi -p` started from the chat with `!` went through the recorder: its request was recorded and its session file read (measured). No extension was run.
- SIGTERM behaviour and exit codes other than 0 on `/quit`: unknown.

## 8. Things Goal Cup cannot isolate

- On exit Pi prints a `pi --agent-dir ... --session ...` command (measured). Run by hand, it starts Pi outside the recorder. The end screen says to use `goalcup continue`.
- Extensions run inside Pi with its full permissions. One that opens its own connection around the proxy, or starts work on another machine, is not stopped.
- The participant's `~/.agents/skills` is still read, since the connector leaves `HOME` alone ([skills](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/skills.md)). `AGENTS.md` and `CLAUDE.md` files in folders above the project load too.
- The proxy keys in `auth.json` are checked at start and continue, not while Pi runs.
- Calls to the providers in section 6 whose hosts are not listed.

## 9. Quirks and open questions

- No update installs by itself was found in the docs; `pi update` is typed by hand. The connector sets `PI_SKIP_VERSION_CHECK=1`.
- Not run: a call a provider accepted, a tool call from a model, a subagent extension, any OAuth sign-in, macOS, Windows, WSL2, and a Pi installed by `install.sh`.
- Unknown: how Pi's editor takes a very long pasted first message under goalcup's paste instruction.

## Run without permission prompts

None needed. Pi "does not ask before every tool call" ([security](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/security.md)), so the connector has no `no_prompts` row.

Project trust is a separate question, asked at start when the folder holds `.pi` settings or resources, or it or a folder above holds `.agents/skills` (the user's own `~/.agents/skills` aside). It is asked on a continue once the agent has made such files (measured with `.pi/settings.json`; `Trust` is the first choice). The connector does not set `defaultProjectTrust`, which would load a folder's extensions without asking; its `first_screen` line says what to choose.

## Pad result

The tier, the tested version and the runs are in [`connectors/tiers.toml`](../../connectors/tiers.toml) and `scripts/pad/rows/PAD-RESULTS.md`; this sheet does not copy them. No pad row has been run for this connector yet.
