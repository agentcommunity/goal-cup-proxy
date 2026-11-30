# Gemini CLI harness facts

Connector id: `gemini-cli` · Facts for version: `0.66.0` · Written by: Goal Cup team · Last checked: 2026-10-31
Public disclosure: yes. Facts come from Google's public Gemini CLI docs and from strings and source of the 0.66.0 npm package. No keys, tokens, account names or personal paths are included.
Status: shipped connector ([`connectors/gemini-cli.toml`](../../connectors/gemini-cli.toml))

Source words: "docs" is [geminicli.com/docs](https://geminicli.com/docs/cli/session-management/) as read on 2026-10-31; "package" is the 0.66.0 npm bundle as read for the connector and the appendix notes of 29 Oct 2026; "unknown" is not measured or read. Nothing was run on a real Gemini CLI this cycle, so no fact here is "measured". The docs pages carry a notice that Gemini CLI was replaced by Antigravity CLI on 18 Jun 2026 for unpaid and Google One users; paid API keys and Code Assist licences still work.

## 1. Run one prompt, in chat mode first

- `gemini` with no argument opens the interactive session. `gemini --resume` (or `-r`) loads the most recent session; `/resume` opens the session browser ([docs](https://geminicli.com/docs/cli/session-management/)).
- The connector's `resume` is `["--resume", "latest"]`. The docs page read shows `--resume` alone, an index or a session id; `latest` is not on it. The word comes from the 0.66.0 package check named in the connector header.
- `gemini -p "<prompt>"` is the one-shot form; it is not chat mode and is not used. How to quit: unknown.

## 2. Install and record a version

- `npm install -g @google/gemini-cli@0.66.0`, Node 20 or later (package metadata). A stable release comes out weekly, on Tuesdays (npm, 29 Oct).
- `gemini --version` prints the version (unverified on this page set). The connector sets no `version` key, so any build runs and the `start` event records the one that ran.

## 3. Where it keeps things, per OS

| | macOS | Linux | Windows |
|---|---|---|---|
| Config dir | `~/.gemini/`, with `settings.json`; project `.gemini/settings.json` ([docs](https://geminicli.com/docs/reference/configuration/)) | same | unknown |
| Session store | `~/.gemini/tmp/<project>/chats/` ([docs](https://geminicli.com/docs/cli/session-management/)) | same | unknown |
| Logs / cache | unknown | unknown | unknown |
| Env vars that move these | `GEMINI_CLI_HOME`: "the root directory for user-level config and storage", and the CLI creates `.gemini` inside it (docs) | same | same |

The connector sets `GEMINI_CLI_HOME` to the isolated home, so every `~/.gemini` path above sits at `{home}/.gemini`. The `.env` file is searched from the working folder upward, stopping at the folder with `.git` or the home folder, then `~/.env`; the first one found is used and they are not merged (docs). The connector reads `{home}/.gemini/.env`, `{workspace}/.gemini/.env` and `{workspace}/.env` for host hints; a `.env` in a parent folder above the workspace, or the real `~/.env`, is not read.

## 4. Session format and identity

- JSONL, one file per session: `chats/session-<timestamp>-<first 8 of the id>.jsonl`. A subagent has its own file at `chats/<parent session id>/<subagent session id>.jsonl` (package). Older `.json` session files are still read by Gemini; the connector reads only `.jsonl`.
- Record shapes, measured on 0.66.0: line 1 is the session's metadata (`sessionId`, `kind` `main` or `subagent`, times). Later lines are messages (`id`, `timestamp`, `type` `user` or `gemini`; a `gemini` message has `model` and `tokens` with `input`, `output`, `cached`, `thoughts`), plus `$set`, `$patch` and `$rewindTo` lines. Each `gemini` message is written twice under the same `id`. No field names the parent; the folder name does.
- The verifier reads one native call per `gemini` message `id` (the last copy), with its model and token counts, and nothing else from the line. Its `tokens` equal the reply's `usageMetadata` (`input` is `promptTokenCount`, `output` is `candidatesTokenCount`, `cached` is `cachedContentTokenCount`), and its `timestamp` is just after the reply ends. The requests carry no session id, so the calls join the wire by time, the wire call with the same usage first. A utility call that no chat file holds stays wire-only.
- `<project>` comes from a project registry, not a plain hash of the path; the docs call it `<project_hash>`. The exact rule is unknown, so the connector matches `**/chats/**/*.jsonl` under `{home}/.gemini/tmp`.
- Retention: `general.sessionRetention` is on by default with `maxAge` `30d`; deleting a session also deletes its logs and tool outputs (docs). A week-long run is inside that.

## 5. Auth

- Three ways in: sign in with Google, `GEMINI_API_KEY` from Google AI Studio, or Vertex AI (Application Default Credentials, a service account JSON or `GOOGLE_API_KEY`) ([docs](https://geminicli.com/docs/get-started/authentication/)). Variables can be kept in `.gemini/.env`.
- Sign-in is "cached locally"; the docs do not name the file. The package uses `oauth_creds.json` in the config folder or the system keyring. The connector lists `{home}/.gemini/.env` and `{home}/.gemini/oauth_creds.json` as secret files.
- Does the harness have a variable that moves its config and login? Yes, `GEMINI_CLI_HOME`; the connector sets it. A login kept in the system keyring is outside the isolated home (section 8).

## 6. Network

- Proxy: `HTTPS_PROXY`, `https_proxy`, `HTTP_PROXY`, `http_proxy` are read, and a global undici proxy agent honours `NO_PROXY` (package). There is no settings key for it, so nothing to refuse. Node: yes; `NODE_USE_ENV_PROXY` is not needed, goalcup sets it anyway.
- CA: `NODE_EXTRA_CA_CERTS` adds to the roots ([docs](https://geminicli.com/docs/resources/troubleshooting/)). It must be in the real launch environment, not in a `.env` file (package; issue 25987).
- Hosts: `generativelanguage.googleapis.com` is a provider host. `cloudcode-pa.googleapis.com` is a vendor host: it carries both the Code Assist model calls and the sign-in calls of Google sign-in, so goalcup cannot decrypt one and not the other. `oauth2.googleapis.com` and `accounts.google.com` are never decrypted. Usage statistics go to `play.googleapis.com/log` (package) and pass as a tunnel.
- Model address: `GOOGLE_GEMINI_BASE_URL` points the API-key route at another URL, which must be HTTPS unless it is local ([docs](https://geminicli.com/docs/reference/configuration/)); `CODE_ASSIST_ENDPOINT` does the same for Code Assist (package). The connector hints both, in the three `.env` files above and in the participant's environment. goalcup never sets either.
- Calls are HTTP/1.1 through undici; no WebSocket on the chat path (package, unverified by a run).

## 7. Process model

- `gemini` relaunches itself as a child `node` process with the same environment, and forwards termination signals to it (package, release notes 0.66.0). Exit codes: unknown.
- Local subagents run in the main process, each in its own context loop ([docs](https://geminicli.com/docs/core/subagents/)): `codebase_investigator`, `cli_help` and `generalist` are on by default, `browser_agent` is off. Each writes its own session file (section 4).
- Remote subagents use the Agent2Agent protocol (docs).
- The sandbox (`--sandbox`, `tools.sandbox`, `GEMINI_SANDBOX`) runs the whole CLI again, in Docker or Podman on Linux and `sandbox-exec` on macOS. A container gets the proxy variables only with `GEMINI_SANDBOX_PROXY_COMMAND`, and neither the CA nor `GEMINI_CLI_HOME`, so nothing in it would be recorded (source, `sandbox.ts`). `GEMINI_SANDBOX` beats the flag and the settings, and a `.env` never overwrites a variable already set (source, `sandboxConfig.ts`, `settings.ts`). The connector sets `GEMINI_SANDBOX=false`, so the sandbox is off for the run, on macOS too, and the `first_screen` line says so.

## 8. Things Goal Cup cannot isolate

- Remote A2A subagents: the model work happens on the server the participant names, so the wire shows only the request Gemini sends there.
- `cloudcode-pa.googleapis.com` mixes model calls with sign-in calls (section 6).
- The browser agent starts Chrome with a profile under `~/.gemini/cli-browser-profile/` (docs).
- The system keyring, if sign-in is kept there.
- An editor connection. In a VS Code terminal Gemini CLI offers its IDE companion at first start; once it is on, it adds open files, the cursor and up to 16 KB of selection to turns as user-role parts (upstream `client.ts`, `AppContainer.tsx`). The connector's `update_off` rows write `ide.enabled = false` and `ide.hasSeenNudge = true` at every start, so the offer never shows and a yes to it is undone.

## 9. Quirks and open questions

- `general.enableAutoUpdate` is `true` by default and has no environment switch (docs). The connector's `update_off` row writes `false` into `{home}/.gemini/settings.json` at every start and continue.
- Unknown: whether `-p` runs check for updates, the Windows paths, how to quit, exit codes, the project registry rule.

## Run without permission prompts

The connector has no `no_prompts` row: the 0.66.0 package ignores `general.defaultApprovalMode = "yolo"` in settings (its startup code takes the settings value only when it is not `yolo`; 0.71.1 the same). The switch is the launch flag `--approval-mode yolo` (`--yolo` is deprecated; [CLI reference](https://geminicli.com/docs/cli/cli-reference), read 26 Nov 2026). It is the connector's `no_prompts_args`, so `goalcup start` and `continue` add it when the participant said yes at setup. An untrusted folder turns it back to `default`, and the docs disagree on whether folder trust is on by default ([trusted folders](https://geminicli.com/docs/cli/trusted-folders) says off, the [configuration reference](https://geminicli.com/docs/reference/configuration/) gives `security.folderTrust.enabled` default `true`; both read 26 Nov 2026). The pad sets `GEMINI_CLI_TRUST_WORKSPACE=true`, so it does not show this; the connector's `first_screen` tells the participant to trust the folder if asked. `security.disableYoloMode` makes Gemini CLI refuse to start with the flag, and Ctrl+Y in the TUI switches yolo off again.

### Subagent Shell stop with yolo on: not verified, no setting found

Sweep 2 and the full2 run saw the generalist subagent's Shell call stop at "Untrusted Command Flags ... Allow execution of [Shell]?" even with yolo on. In the 0.66.0 package (read keyless from `npm pack @google/gemini-cli@0.66.0`) the check runs after the yolo ALLOW and turns it back into ask. It reads the chat history for untrusted-context flags, so it hits the subagent, whose history carries tool output. No setting feeds it, so the connector stays without a `no_prompts` row. Owner question open: should the pad rig answer this prompt, or is the case attended-only. The vendor pages could not be fetched in this pass and the end-to-end stop was not exercised (it needs a key); PRD-12's pad rerun covers it.

## Pad result

The tier, the tested version and the runs are in [`connectors/tiers.toml`](../../connectors/tiers.toml) and `scripts/pad/rows/PAD-RESULTS.md`; this sheet does not copy them.
