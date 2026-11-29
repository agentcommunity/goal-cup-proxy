# Aider harness facts

Connector id: `aider-cli` · Facts for version: `0.86.2` · Written by: Dry Run (outside contributor) · Last checked: 2026-11-29
Public disclosure: yes. Facts come from Aider's public docs and from the `aider-chat` 0.86.2 package source. No keys, tokens, account names or personal paths are included.
Status: shipped connector ([`connectors/aider-cli.toml`](../../connectors/aider-cli.toml))

Source words: "docs" is [aider.chat/docs](https://aider.chat/docs/) as read on 2026-11-29
([options](https://aider.chat/docs/config/options.html), [.env](https://aider.chat/docs/config/dotenv.html),
[.aider.conf.yml](https://aider.chat/docs/config/aider_conf.html), [commands](https://aider.chat/docs/usage/commands.html),
[analytics](https://aider.chat/docs/more/analytics.html), [install](https://aider.chat/docs/install.html),
[DeepSeek](https://aider.chat/docs/llms/deepseek.html)); "source" is the `aider-chat==0.86.2` wheel from PyPI, read on
2026-11-29; "measured" is that wheel run on Linux x86_64 with Python 3.12 in a throwaway home, with no key and no model
call. No model call was made, so nothing about the wire is measured.

## 1. Run one prompt, in chat mode first

- `aider` with no argument opens the chat in the current folder (docs). The participant types the prompt at the `>`
  prompt. `/exit` or `/quit` ends it (docs, commands).
- `--restore-chat-history` reloads the earlier chat from `.aider.chat.history.md` (docs, options). It is the
  connector's `resume`. There is no session id: one history file per repository.
- Outside a git repository Aider asks "No git repo found, create one to track aider's changes (recommended)?" and
  creates one on yes (source, `aider/main.py`).

## 2. Install and record a version

- `uv tool install --python 3.12 aider-chat==0.86.2`, or `python -m pip install aider-chat==0.86.2` in a virtualenv.
  The docs' own route is `python -m pip install aider-install && aider-install` (docs, install), which does not pin a
  version. The package needs Python 3.10 to 3.12 (`Requires-Python: <3.13,>=3.10`, source).
- `aider --version` prints `aider 0.86.2` (measured).

## 3. Where it keeps things, per OS

| | macOS | Linux | Windows |
|---|---|---|---|
| Config dir | `.aider.conf.yml` in `$HOME`, the git root and the current folder, the last one winning; `.env` in the same three places, loaded in that order with `override=True` (docs; source, `load_dotenv_files`) | same | unknown |
| Session / transcript store | `.aider.chat.history.md` and `.aider.input.history` at the git root, else the current folder (source, `aider/args.py`; measured) | same | unknown |
| Logs / cache | `$HOME/.aider/` (`analytics.json`, `installs.json`, `caches/`, `oauth-keys.env`) (source; measured); `.aider.tags.cache.v4/` in the repository | same | unknown |
| Env vars that move these | none for `$HOME/.aider`; every option has an `AIDER_<OPTION>` variable (docs, options), e.g. `AIDER_CHAT_HISTORY_FILE` | same | unknown |

The connector points `HOME` at the isolated home, so `$HOME/.env`, `$HOME/.aider.conf.yml` and `$HOME/.aider/` sit
under `{home}`. The two history files stay in the workspace.

## 4. Session format and identity

- `.aider.chat.history.md` is Markdown, appended as the chat goes (`# aider chat started at <time>`, then `#### `
  user lines and the replies). One file per repository, shared by every session there (source; measured: the header
  line is written at start).
- `.aider.llm.history` (every message sent to the model) is written only with `--llm-history-file` (docs, options);
  the connector does not set it.
- No session id exists. No reader in goalcup-verify reads this Markdown, so the connector has no `[usage]` table:
  usage is wire only.

## 5. Auth

- API keys only, from `<PROVIDER>_API_KEY` variables (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `DEEPSEEK_API_KEY`, ...),
  `--api-key provider=<key>`, `--openai-api-key`/`--anthropic-api-key`, a `.env` file or `.aider.conf.yml` (docs).
- With no key, Aider offers to sign in to OpenRouter in the browser (OAuth) and saves the key to
  `$HOME/.aider/oauth-keys.env` (source, `aider/onboarding.py`, `aider/main.py`).
- Does the harness have a variable that moves its config and login? No. The connector's `home` points `HOME` into the
  isolated home, so a key written to `{home}/.env` or the OpenRouter sign-in lasts.

## 6. Network

- CA: Aider calls models through litellm and httpx 0.28.1 (source). httpx reads `SSL_CERT_FILE` when set (it replaces
  certifi's roots), litellm reads `SSL_CERT_FILE` and `SSL_VERIFY`, and `requests` (update check, model metadata) reads
  `REQUESTS_CA_BUNDLE` (source). goalcup sets all of these, so no `ca_env` is needed. Not measured against a proxy.
- Proxy: httpx and `requests` honour `HTTPS_PROXY` on their own (`trust_env`, source). Not measured.
- Where the chosen service is saved: `openai-api-base` in `.aider.conf.yml`, `OPENAI_API_BASE` and the litellm
  `<PROVIDER>_API_BASE` variables in `.env` or the environment, and `extra_params.api_base` per model in
  `.aider.model.settings.yml` (docs). `/model` inside a session switches the model but rewrites no file (docs, commands).
  These are the connector's `host_hints`. Otherwise litellm picks the provider's default host from the model name
  (`deepseek/...` is `api.deepseek.com`), all on the shared list.
- Other hosts: `pypi.org` (update check, `--check-update`), `raw.githubusercontent.com` (litellm's model price list),
  `openrouter.ai` (its model list and sign-in), `us.i.posthog.com` (analytics, opt-in) (source). Responses are streamed
  over HTTPS (SSE); no WebSocket.
- Base-URL override variables: `OPENAI_API_BASE`, `AIDER_OPENAI_API_BASE`, the litellm `*_API_BASE` ones. Goal Cup never
  sets them.

## 7. Process model

- One Python process. No subagents. Architect mode (`--architect`) makes two model calls per turn, an architect and an
  editor model, in the same process; a weak model writes commit messages and chat summaries (docs, options).
- Shell commands the model proposes run as child processes after a "Run shell command?" question (source).
- Aider commits each edit to git by itself (`--auto-commits`, on by default); it never pushes (docs, options).
- Ctrl-C once interrupts a reply, twice exits; exit codes: unknown.

## 8. Things Goal Cup cannot isolate

- **With prompts off, Aider never runs a shell command.** `--yes-always` answers no to every "Run shell command?"
  question (`explicit_yes_required=True`, source `aider/coders/base_coder.py` and `aider/io.py` 0.86.2). So the agent
  cannot run `git push`, the tests or `goalcup time-left`; it commits only. Answering the question by hand is typing,
  which [RULES](../RULES.md#one-prompt-then-only-keep-going) forbids. An `auto-test: true` with a `test-cmd` runs a
  command after each edit without a question (docs, options); whether that may carry the push is for the organizers.
- `set-env` in `.aider.conf.yml` or `AIDER_SET_ENV` can set any variable, a proxy one included. `refuse_if_set` reads
  keys, not values, so this is not checked.
- A workspace below an existing git root writes the history files at that root, outside the workspace, where goalcup
  does not read them.
- A `.env` or `.aider.conf.yml` in the participant's real home is not read (HOME moves); the key has to be in the
  isolated home.

## 9. Quirks and open questions

- On a new home Aider may ask about analytics and release notes; the connector sets `AIDER_ANALYTICS=false`,
  `AIDER_SHOW_RELEASE_NOTES=false` and `AIDER_CHECK_UPDATE=false`, so it asks neither (measured: the variables are read).
  With `--yes-always` and no `AIDER_ANALYTICS`, the analytics question would be answered yes (source, `aider/main.py`).
- In a repository Aider asks to add `.aider*` to `.gitignore`; with prompts off it says yes (source; measured).
- Unknown: whether git commits work with the isolated `HOME` (Aider reads `user.name` for its commit author), Windows
  paths, exit codes.

## Run without permission prompts

`yes-always: true` in `.aider.conf.yml` (or `--yes-always`, `AIDER_YES_ALWAYS`) answers yes to every question except
shell commands (docs, options; source). The connector's `no_prompts` row writes it into `{home}/.aider.conf.yml`. See
section 8: shell commands stay off.

## Pad result

Not run: the pad needs a real key. The offline check (the skill's recipe, step 3) passed on 2026-11-29. Tier from the
full run on staging: not run.
