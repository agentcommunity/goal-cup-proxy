# OpenHands CLI harness facts

Connector id: `openhands-cli` · Facts for version: `1.16.0` · Written by: Dry Run (outside contributor) · Last checked: 2026-11-29
Public disclosure: yes. Facts come from OpenHands' public docs, the public PyPI packages (`openhands` 1.16.0, `openhands-sdk` 1.21.0) and the 1.16.0 build installed into a throwaway venv and run offline. No keys, tokens, account names or personal paths are included.
Status: shipped connector ([`connectors/openhands-cli.toml`](../../connectors/openhands-cli.toml))

Source words: "docs" is [docs.openhands.dev](https://docs.openhands.dev/openhands/usage/cli/installation) as read on 2026-11-29; "source" is the installed `openhands_cli` and `openhands.sdk` packages at the versions above, read on 2026-11-29; "measured" is that build run offline on Linux x86_64 with a fake key and a local listener as `HTTPS_PROXY` (no model call reached a provider); "unknown" is not measured or read. No model call was made through goalcup on a real OpenHands this cycle.

## 1. Run one prompt, in chat mode first

- A bare `openhands` opens the terminal UI (Textual) in the current folder (`openhands --help`). The participant types the prompt in the input box and presses Enter. The ready screen says "What do you want to build?" (source, `tui/content/splash.py`).
- Quit: `/exit`, which asks for a confirmation unless `--exit-without-confirmation` is given (source, `tui/core/commands.py`, `entrypoint.py`).
- Reopen the most recent conversation: `openhands --resume --last` (`--help`; source, `handle_resume_logic`). The connector's `resume`.
- `--headless -t <task>` is a one-shot mode, not chat mode, and is not used.

## 2. Install and record a version

- `uv tool install openhands --python 3.12` ([docs](https://docs.openhands.dev/openhands/usage/cli/installation)); a pinned build is `openhands==1.16.0`. A standalone binary is also offered by `install.openhands.dev/install.sh` (docs; not tried).
- Measured: `uv tool install openhands --python 3.12` on 29 Nov 2026 installed 1.16.0 into an environment without `authlib`, and `openhands` then failed at import (`ModuleNotFoundError: No module named 'authlib'`). `--with authlib` fixed it. This is a packaging bug of that day's resolution, not a goalcup matter; the pad file's `install` carries `--with authlib`.
- `openhands --version` prints `OpenHands CLI 1.16.0` on stdout; a banner box with the SDK version goes to stderr (measured). `OPENHANDS_SUPPRESS_BANNER=1` hides the banner.

## 3. Where it keeps things, per OS

| | macOS | Linux | Windows |
|---|---|---|---|
| Config dir | `~/.openhands/` (`agent_settings.json`, `cli_config.json`, `mcp.json`) (docs, source) | same | unknown (use WSL2) |
| Session / transcript store | `~/.openhands/conversations/<id>/` (source) | same | unknown |
| Logs / cache | `~/.openhands/cache/` (source, ACP mode only) | same | unknown |
| Env vars that move these | `OPENHANDS_PERSISTENCE_DIR` (all but `cli_config.json`), `PERSISTENCE_DIR` (`cli_config.json` only), `OPENHANDS_CONVERSATIONS_DIR` (conversations only) (source, `locations.py`, `stores/cli_settings.py`) | same | unknown |

Measured on Linux: with both variables set, a headless run wrote only under that folder. The connector points both at `{home}`.

## 4. Session format and identity

- One folder per conversation, named by the conversation's UUID in hex: `conversations/<hex>/base_state.json` (a snapshot of the agent and state) and `conversations/<hex>/events/event-<NNNNN>-<event-uuid>.json`, one JSON file per event, written once (source, `sdk/conversation/persistence_const.py`; measured). The first event is a `SystemPromptEvent`.
- Subagents (the default `task_tool_set`, and the older delegate tool) are their own conversations under `conversations/<parent>/subagents/<child>/` with the same layout (source, `tools/task/manager.py`, `tools/delegate/impl.py`).
- The connector copies `**/events/event-*.json` as snapshots. `base_state.json` is not copied: its LLM key fields are written as `**********` (measured), but it holds the secret registry, and the events carry the story.
- The wire request names no thread that goalcup knows (unknown whether litellm sends a session header), and no `goalcup-verify` reader reads this format, so the connector has no `[usage]` table: per-thread usage comes from the wire only. A reader for this format is a core PR.

## 5. Auth

- Bring a key, entered in the settings screen on first run; it is saved in clear in `agent_settings.json` at `llm.api_key` (source, `stores/agent_store.py`). The `openhands` provider uses an OpenHands LLM key ([docs](https://docs.openhands.dev/openhands/usage/llms/openhands-llms)).
- `openhands login` stores an OpenHands Cloud key in `cloud/api_key.txt`, mode 0600 (source, `auth/token_storage.py`). It is for `openhands cloud`, not for local runs.
- Environment variables `LLM_API_KEY`, `LLM_MODEL`, `LLM_BASE_URL` are ignored unless `--override-with-envs` is given (`--help`). The connector does not pass it, so the key reaches the harness as a file in its config home, made in `goalcup setup`.
- Does the harness have a variable that moves its config and login? Yes, `OPENHANDS_PERSISTENCE_DIR` (plus `PERSISTENCE_DIR` for `cli_config.json`).
- A `.env` in the working folder is loaded with `override=False` (source, `entrypoint.py`): it cannot beat the variables goalcup sets.

## 6. Network

- CA: no own variable. Model calls go through litellm (1.111.1), which honours `SSL_CERT_FILE` as its CA bundle when set (source, `litellm/llms/custom_httpx/http_handler.py`); goalcup sets it to OS roots plus the run CA. No `ca_env` needed. Not measured with a TLS-terminating proxy.
- Proxy: yes, on its own. Measured: with `HTTPS_PROXY` pointing at a local listener, the model call for `anthropic/...` arrived as `CONNECT api.anthropic.com:443`. Python, so `NODE_USE_ENV_PROXY` does not matter.
- Where the chosen service is saved: `agent_settings.json`, key `llm.base_url` (and `condenser.llm.base_url` for the condenser's LLM), written by the settings screen; a direct provider such as `anthropic/` or `deepseek/` leaves it empty and litellm picks the provider's own host (source). `/settings` inside a session rewrites the file. Those are the connector's `host_hints`.
- Fixed service: the `openhands` provider sends to `https://llm-proxy.app.all-hands.dev/` (source, `sdk/llm/llm.py`; [docs](https://docs.openhands.dev/openhands/usage/llms/openhands-llms)). This PR adds it to `vendor` in `connectors/model-hosts.toml`. The critic, on by default with that provider, posts to `llm-proxy.app.all-hands.dev/vllm` (source, `sdk/critic/impl/api/client.py`): the same host, so it is recorded too.
- Other hosts measured at start: `pypi.org` (update check), `github.com` and `raw.githubusercontent.com` (skills and the litellm model price list). All are on the `expected` list. Critic feedback goes to PostHog at `us.i.posthog.com` (source); it is a tunnel.
- Base-URL overrides: `LLM_BASE_URL` only with `--override-with-envs`. Goal Cup never sets them.

## 7. Process model

- One Python process. Subagents run as further conversations in the same process (source), so they share the proxy and CA. The terminal tool runs commands in a tmux session on its own socket, `openhands`, or a subprocess (source, `tools/terminal`); they inherit the environment.
- SIGTERM and exit codes: unknown.

## 8. Things Goal Cup cannot isolate

- A `DISABLE_AIOHTTP_TRUST_ENV=true` in the participant's shell or the folder's `.env` makes litellm's aiohttp path ignore `HTTPS_PROXY` (source); the calls would then be tunnels nowhere, i.e. not recorded. Unknown whether the CLI's default path uses aiohttp or httpx.
- The OpenHands Cloud (`openhands cloud`) and the GUI server (`openhands serve`, Docker) run elsewhere and are not this harness; a run uses the terminal UI only.
- MCP servers in `mcp.json` open their own connections.

## 9. Quirks and open questions

- `cli_config.json` follows `PERSISTENCE_DIR`, not `OPENHANDS_PERSISTENCE_DIR` (source): an upstream inconsistency the connector covers by setting both.
- Not run in the terminal UI with a live key: the first-run settings screen, the ready text and `/exit` are read from source.

## Run without permission prompts

The default confirmation mode is always-ask (`--help`). The only switch is the launch flag `--always-approve` (alias `--yolo`), which approves every action, shell commands and `git push` included (source, `entrypoint.py`); `/confirm` changes it inside a session only. It becomes the connector's `no_prompts_args`.

## Pad result

The tier, the tested version and the runs are in `connectors/tiers.toml` and `scripts/pad/rows/PAD-RESULTS.md`; this sheet does not copy them.
