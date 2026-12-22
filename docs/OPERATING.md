# Operating Goal Cup

The runbook for organizers: where things run, the dates, how to deploy, test runs, how to fetch and
check a run, what a run whose recording is off looks like, what storage costs, what to do on a bad day,
and how to release. A developer's path (build, gate, one capture) is in the [README](../README.md). The
server's design and operator steps are in the [Worker README](../server/worker/README.md); its wire
contract is [UPLOAD-API](UPLOAD-API.md).

Never write a secret, a key value or a real key file's path into a doc, an issue, a log or a chat; a
pattern such as `~/.pad-keys/<key name>` names no key. This page names secrets only.

## Where things run

| | Production | Staging | Local |
|---|---|---|---|
| Worker | `goalcup-ingest` at `https://ingest.agentcommunity.org` (custom domain, no workers.dev) | `goalcup-ingest-staging` at `https://<staging host>` | `npm run dev` at `http://localhost:8787` |
| Trace bucket | `goalcup-traces` (lock on `traces/goalcup-cup-2026/` only) | `goalcup-traces-staging` (no lock) | simulated on disk |
| Usage bucket | `goalcup-usage` (the owner creates it with the production deploy) | `goalcup-usage-staging` | none |
| Competition event | `EVENT_ID` in `wrangler.toml`: `goalcup-dryrun-2026`, and from `NEXT_EVENT_FROM` on `NEXT_EVENT_ID`: `goalcup-cup-2026` | `goalcup-dryrun-staging` | any |
| Dry-run note, cup note | `EVENT_NOTE`, sent to every competition run in `EVENT_ID`; `NEXT_EVENT_NOTE`, sent to every one in `NEXT_EVENT_ID` | `EVENT_NOTE` only | none |
| Practice event | `goalcup-practice` (always open, 10-minute runs) | `goalcup-practice-staging` | any |
| Test event | `test` | `test-staging` | any |
| Database | the website's Supabase project, schema `goal_cup_tracer` | the same project | JSON state in the simulated bucket |
| Supabase key | `goalcup_ingest_production` (acts as `service_role`) | `goalcup_ingest_staging` (acts as `service_role`; every call sends `x-goalcup-deployment: staging`) | none |
| Run emails | the website's email queue (the cron hands each due notice to it) | the same queue; every mail goes to `delivered@resend.dev` | none (the outbox rows stay under `state/notices/`) |
| Test approval route | never | on (`STAGING=on` and the `TEST_APPROVAL_KEY` secret) | on (`.dev.vars`) |
| Approval page | `https://agentcommunity.org/goalcup/approve` (the website) | the same | the test route |

Test runs live under four bucket and prefix pairs, and only these:

| Bucket | Prefix |
|---|---|
| `goalcup-traces` | `traces/test/` |
| `goalcup-traces-staging` | `traces/test-staging/` |
| `goalcup-usage` | `usage/test/` |
| `goalcup-usage-staging` | `usage/test-staging/` |

Test prefixes are never locked. The website repo owns the schema, migrations, sign-up, terms and the
approval page. A schema change is a website migration; copy it to `server/worker/sql/goal-cup-tracer-upload.sql`
in the same change. During the event week, schema changes are add-only. The migrations the Worker needs
are all applied ([Worker README](../server/worker/README.md#how-it-is-built)).

## Dates and checklist

All times UTC.

| Date | What |
|---|---|
| From 23 Oct until the start window opens | Dry-run window (production, `goalcup-dryrun-2026`). Dry runs can start on any day inside it. |
| Before the start window opens | The cup release, from `main` ([Releasing](#releasing)): connectors, the skill, the push block and every screen are compiled in, so whatever a participant must get merges before its tag. Then `MIN_COMPETITION_VERSION` is raised to it and production deployed ([steps](../server/worker/README.md#set-the-minimum-competition-version)). Releases may continue during the cup. |
| The moment the start window opens | The Worker switches to the cup event by itself: no deploy ([EVENT_ID switch](../server/worker/README.md#event_id-switch)). The start window itself: [RULES](RULES.md#timeline). |
| Start window | Date and length: [RULES](RULES.md#timeline). |
| 168 hours after each start | That run's deadline. The latest run ends 192 hours after the window opens. |

Before the window opens:

1. The `goalcup-cup-2026` row in the website's `events` table has `start_window_opens` and
   `start_window_closes` equal to the start window's opening and closing times from
   [RULES](RULES.md#timeline) (UTC).
2. The cup release is GitHub's latest release, and production carries the Worker from `main` at the cup release's commit or later ([Deploy](#deploy); the live deployment's message names its commit), with `MIN_COMPETITION_VERSION` at the cup release. `curl -s https://ingest.agentcommunity.org/v1/connectors | jq '.connectors | length'` prints the number of connector files (`ls connectors/*.toml | grep -cvx -e connectors/model-hosts.toml -e connectors/tiers.toml`), so a harness merged without a Worker deploy shows.
3. The live Worker holds `NEXT_EVENT_ID` = `goalcup-cup-2026` and `NEXT_EVENT_FROM` = the moment the start window opens (`npx wrangler versions view <version-id>`), so it switches to the cup event by itself ([EVENT_ID switch](../server/worker/README.md#event_id-switch)). Staging keeps its own event ids.
4. The pad's release rows hold ([Releasing](#releasing)).
5. RULES' [Timeline](RULES.md#timeline) names the cup release's tag date: no `<TAG DATE>` is left.
6. `GET https://ingest.agentcommunity.org/v1/health` answers `{"status":"ok"}`, and one practice run
   against production started, sealed and fetched cleanly ([Fetch and check a run](#fetch-and-check-a-run)).
7. Test runs are deleted ([Test runs and the pad](#test-runs-and-the-pad)) and the bucket lock rule still
   covers `traces/goalcup-cup-2026/`.
8. `MAINTENANCE` is `off`.
9. `GITHUB_TOKEN` does not expire before 48 hours after the last run's deadline: every competition
   start and every judged commit asks GitHub with it.

The cron hands at most 200 due emails to the website's email queue each 5-minute tick, oldest first
(the most the database takes in one call). A burst of 1,500 `started` mails at the window opening is
handed off in 8 ticks, about 40 minutes, and the website's queue sends them.

## Deploy

Every deploy is a `wrangler` command run in `server/worker`, from `main`, under the rules of [Deploy checks](../server/worker/README.md#deploy-checks): exactly one new
deployment, the domain still routes to `goalcup-ingest`, variables come from `wrangler.toml` only.

```sh
npm ci && npm test                                            # type-check, unit and end-to-end tests
SHA=$(git rev-parse --short HEAD)                             # the live deployment names its commit
CLOUDFLARE_ACCOUNT_ID=<id> npx wrangler deploy --env staging --tag "$SHA" --message "$SHA"  # staging
CLOUDFLARE_ACCOUNT_ID=<id> npx wrangler deploy --tag "$SHA" --message "$SHA"                # production: top level, no --env
```

**Staging (agents may).** Deploy with `--env staging` from `main`. It carries the same
`MIN_COMPETITION_VERSION` as production (`test/config.test.ts` fails if they differ), and every pad run uploads to it.

**Production (the owner, after the merge to `main`).** The first 1.0 deploy was done on 27 Nov 2026
([Deploying 1.0](../server/worker/README.md#deploying-10)). Every later one is from `main` with
every deploy check, and `npx wrangler versions view <version-id>` must show the `MIN_COMPETITION_VERSION`
`wrangler.toml` holds.
There is no rollback to the 0.7 Worker. A bad 1.0 Worker is held with `MAINTENANCE=on` and fixed forward
([Maintenance](../server/worker/README.md#maintenance-on-and-off); [Rollback](../server/worker/README.md#rollback),
only to a 1.0 version).

Secrets are set with `npx wrangler secret put <NAME>` (add `--env staging` for staging): `SUPABASE_URL`,
`SUPABASE_KEY`, `RATE_LIMIT_KEY`, `GITHUB_TOKEN`, and for staging only `TEST_APPROVAL_KEY`
([meanings](../server/worker/README.md#configuration)). Never set `DB_BACKEND=local` or `TEST_APPROVAL_KEY`
in the production block; `test/config.test.ts` fails if you do. Watch a deploy with `npx wrangler tail`; the
log lines are listed under [Logs](../server/worker/README.md#logs).

## Test runs and the pad

<a id="test-runs"></a>

An organizer test run is a run in the test event. Only members on `goal_cup_tracer.test_operators` can open
one ([Add a test operator](../server/worker/README.md#add-a-test-operator)). It replaces nothing, is never
replaced, is left out of public numbers, and its emails go to the operator marked `[TEST]`.

The pad answers whether a connector, on this build, against staging, records and uploads a copy the
server holds whole. `python3.11 scripts/pad/pad scripts/pad/runs/<mode>.toml` runs it in a build sandbox
and prints one table; the ladder is `micro`, `cycle` and `full`, and the other files in
`scripts/pad/runs/` are Linux tier rows (`core-claude-code`, `core-codex`, `core-hermes`), a template (`mini`) and a fallback (`kill-codex`) row. Exit 0 means every row passed, 1 a
failure, 3 inconclusive, 2 a usage error. The staging Worker's address is not in the repo: set `PAD_STAGING_URL` (an `https` address whose first host label contains `staging`) or `staging_url` in an untracked settings file. Model keys are named in `scripts/pad/pad.toml` and read by name
from the conductor's environment; they and the staging approval and database credentials never enter the
sandbox. `scripts/pad/table` writes the rows and `PAD-RESULTS.md` (it keeps every committed row: to drop one, delete
its line in `scripts/pad/rows/pad-rows.jsonl`, and its folder under `pad-out/` on this machine, and run it again; when two rows PRs
from two machines conflict on the files it writes, take main's copies with `git checkout origin/main -- scripts/pad/rows connectors/tiers.toml`
and run it again), and
`scripts/pad/table --release-check <commit>` is the release gate ([Releasing](#releasing)). For the core harnesses it needs a passing `full` row for every build in the harness file's `release_versions` on macOS arm64 (`darwin-arm64`). Design and
settings: `scripts/pad/pad.toml` and the mode files in `scripts/pad/runs/`.

Delete every test run, database rows and R2 objects, in one go (from `server/worker`):

```sh
sh scripts/delete-test-runs.sh                              # dry run: prints what would go
sh scripts/delete-test-runs.sh --yes                        # deletes
sh scripts/delete-test-runs.sh --older-than '7 days' --yes  # only runs older than that
```

It needs `psql`, `curl` and `python3`, and `DATABASE_URL` (the website database), `CLOUDFLARE_ACCOUNT_ID`
and `CLOUDFLARE_API_TOKEN` in the environment. The token needs R2 read and write on both traces buckets
and on each usage bucket that exists. It touches only the four bucket and prefix pairs above and lists R2
before the database changes, so a failed listing changes nothing. A usage bucket that is missing or not open
to the token (`404` or `403`) is skipped with one line; a usage bucket skipped under `--older-than` keeps its
test objects until a run without `--older-than` with a token that reaches it. If the script reports objects
not deleted, it lists them in `delete-test-runs.failed`; retry only those with
`sh scripts/delete-test-runs.sh --objects delete-test-runs.failed --yes`. Details:
[Clean up test runs](../server/worker/README.md#clean-up-test-runs).

### Release rows on the Mac

Prerequisites: a clean checkout at the commit to release, `tmux`, the pad's usual environment (model keys,
staging approval and fetch credentials) with `PAD_STAGING_URL` set, staging's test approval answering 200,
the Claude and ChatGPT sign-ins in
`GOALCUP_SIGNIN_HOME` (default `~/gc-signin/home`), Claude Code and Codex at their harness files' `release_versions` first on `PATH`, and Hermes at its `release_versions` under `HARNESS_INSTALLS`
(default `~/dev/harness-installs/hermes-cli-<version>/bin`).
The sign-in chain's `claude-signin-direct` row starts with `--repo`, as a competition run does. Before each run of the
chain, make an empty public GitHub repository (`gh repo create <owner>/gc-pad-<yyyymmdd-hhmm> --public`) and name it in
`PAD_PUSH_REPO` (`<owner>/<name>`). Put a fine-grained token that may push to it (Contents read and write) in
`~/.pad-keys/push`, one line, mode 0600; pad refuses a `gho_` or `ghp_` token. The model can see this token, so give it
only the pad's repositories. After the round, check that `main` there holds the run's commits, then delete the repository.
Then run `python3 scripts/pad/release-rows`: it builds
HEAD into `~/gc-release-build/<sha8>`, runs the pad's selftest on that build and stops if a control did not read as wanted,
checks the new build reaches staging, runs the rows of
`scripts/pad/runs/release/` in chains at once, and ends with `scripts/pad/table` and the release check.
Run it only after the last merge under `GUARDED` in `scripts/pad/table`: a later change there voids the rows.
If it stops at the reach check, allow that `goalcup` build in Little Snitch (or another network filter) and run it again.
If a sign-in has expired, run setup with the round build, sign in when the harness opens, quit it, then run `--only signin`:

```sh
b=~/gc-release-build/<sha8>   # the build release-rows made
GOALCUP_HOME="${GOALCUP_SIGNIN_HOME:-$HOME/gc-signin/home}" "$b/goalcup" setup --harness claude-code-cli
GOALCUP_HOME="${GOALCUP_SIGNIN_HOME:-$HOME/gc-signin/home}" "$b/goalcup" setup --harness codex-cli
```

Keep that home's path: Claude Code on macOS keys its Keychain login by the config folder's path.

The two exec verdicts stay your judgement: it prints the `goalcup-verify dump` commands and where the verdict files go.
To rerun one chain: `python3 scripts/pad/release-rows --only <chain>` (`--dry-run` lists the chains).

## Fetch and check a run

The Worker keeps bytes and judges nothing; the check runs on a fetched copy, on an organizer machine. The
read-only database URL and a read-only R2 token live there, in the environment, never in a build box, a
log or a command line.

```sh
sh scripts/fetch-run.sh [--bucket B] <run id | entry id> <outdir>   # run id r..., entry id e...
goalcup-verify check --server <outdir>/<entry>                       # exit 0, 1 or 2; 3 means no report
goalcup-verify secrets --known <file> <outdir>/<entry>               # known values and secret shapes
goalcup-verify usage <outdir>/<entry> --out <usage dir>              # model calls and tokens per entry
```

`fetch-run.sh` reads the index in `BEGIN READ ONLY`, downloads every chunk, checks each against its SHA-256
and writes `<outdir>/<entry>/rec.gcr.zst` (the chunks joined in offset order, never decompressed) and
`fetch.json` (the entry row, `complete`, `missing`, every heartbeat row and every chunk). The default bucket
is `goalcup-traces`; for staging pass `--bucket goalcup-traces-staging`. A partial entry is normal and exits
0; `fetch.json` says what is missing. It exits 1 when an object is missing or bad, the chain breaks or the
index has a hole, and it never overwrites. Against a local `wrangler dev` use `--local <persist dir>`.

`check --server` reads the fetched folder; `--json` prints the report, `--local <entry dir>` compares the
server copy with the participant's own entry, and `--known <file>` (one secret value per line) adds the
secrets check. `dump` prints one JSON line per record. `usage` is the next section. The report and its exit codes are in
[RECORD-FORMAT](RECORD-FORMAT.md#the-goalcup-verify-check---json-report).

A record made by goalcup 1.2.0 that holds an armored PGP private key fails the `secrets` check, in
`goalcup-verify check` (exit 2) and in `goalcup-verify secrets`: 1.2.0 does not mask that block. It is the recorder's gap, not the participant's doing.

## The usage command

`goalcup-verify usage` lists the model requests of a fetched run with the model, thread and tokens of
each. It reads the folder offline: no credential, no network, nothing written to the folder it reads.

```sh
goalcup-verify usage <outdir>/<entry> --out <usage dir>   # one entry; the summary and the calls file
goalcup-verify usage <outdir>/<run folder> --out <usage dir>  # every entry in it
goalcup-verify usage <outdir>/<entry>                     # the summary only, one JSON line on stdout
```

The path is an entry folder, a run folder or one part file. `--out <dir>` creates the folder and writes,
per entry, `<name>.json` (the summary) and `<name>.calls.jsonl` (one line per request). `<name>` is the
entry id when it is letters and digits, else the entry's folder name. `--json` prints the summary on
standard output as well. Without `--out` the summary goes to standard output.

Exit 0 when any entry gave output; 3 when none did, and for a wrong command line. In a run folder an
entry that cannot be read gets one line on standard error naming its folder, and the rest go on. If
decoding stops part way through an entry, its summary still comes out with `read_error` true and a line
on standard error: the counts are of what was read.

**`null` means not said, never zero.** A token key the provider did not report is `null`, and a sum
is `null` when no row said it. Every key, the merged count and the coverage line are in
[RECORD-FORMAT](RECORD-FORMAT.md#the-goalcup-verify-usage-files). Neither file holds body text or a
session file path. A job that stores them as JSON in R2 is not in this build yet; until it is, run
the commands above by hand.

## Runs whose recording is off

Each heartbeat carries `recording`: `ok`, `gaps` (something was lost) or `failed` (recording is off now:
the recorder is in null mode and records nothing, or its writer has stalled for over a minute while records wait). `failed` is a
state, not a latch (the heartbeat section of [UPLOAD-API](UPLOAD-API.md)). The first heartbeat that says
`gaps` or `failed` flags the run, and the cron sends the participant one `recording` email. The cron also
mails silence (no heartbeat for 20 minutes, only when the server itself was well) and idle (no written model
request for 3 and 6 hours).

To find a run whose recording stopped, read the `heartbeats` list in its `fetch.json`: `recording`,
`received_at`, `seq`, `model_requests` and `counts` per heartbeat. A `failed` row names when it began.

## Storage cost and the one manual lever

R2 costs $0.015 per GB-month, Class A writes $4.50 per million after 1 million free a month, and egress is
free ([R2 pricing](https://developers.cloudflare.com/r2/pricing/)). Only practice runs have a size limit: 1 GiB
(`PRACTICE_MAX_BYTES`).

| Case | Compressed size (estimate) | Cost |
|---|---|---|
| A 2-hour run at run 1's rate | 75 to 150 MB | under $0.01 a month |
| A busy week at run 1's rate | 10 to 20 GB | $0.15 to $0.30 a month; the competition prefix is locked 180 days, so about $0.90 to $1.80 per run in all |
| 200 agents at once, a week | about 400 GB | about $6 a month |
| 1,500 busy weeks | 15 to 30 TB | $225 to $450 a month |
| A stuck or hostile client at 100 Mbit/s for 8 days | about 8.6 TB | about $130 a month, about $780 over the lock, for that one run |

The guard is a person: the Worker logs `large-run <run_id> stored=<bytes>` at every 10 GiB a run crosses, and
`stored_bytes` per entry is in every `fetch.json`. If a run misbehaves, the one lever is to delete that run's
row in `goal_cup_tracer.run_credentials`: its client then gets `401` and keeps its data, and the server stores nothing more for that run.
That is a hand write to the shared database by the owner, not code. Bytes already under the lock cannot be
deleted for 180 days.

## New harness builds during the event

goalcup never refuses a harness build. The canary only tells the maintainer that a build exists that no pad
row has verified. It covers Claude Code, Codex, Amp and Hermes, needs `npm` and `curl` on PATH, and no keys.

Run `python3.11 scripts/pad/canary` on an always-on maintainer machine every 2 hours for Claude Code, Codex and Hermes, and
hourly for Amp (about 7 npm builds a day, [Amp section 2](harnesses/amp-cli.md#2-install-and-record-a-version)):
`python3.11 scripts/pad/canary --only amp-cli`. Exit 0 means nothing new; 1 a new build, named in its line
(read every line: a lookup can have failed too); 2 a lookup failed or the canary could not start: read the
line, fix it or run again, before assuming nothing is new.

Classify a new build within 2 hours, on the pad (serial, one Mac). Install that exact build on the Mac with the
`install` line of `scripts/pad/harnesses/<id>.toml`, the version changed (for Hermes, the tag and the `--commit`
hash). Copy `scripts/pad/runs/micro.toml`, set its `harness` and `key` lines for that harness (`key` names one
in `scripts/pad/pad.toml`), add `where = "here"` and `build = "/Users/<you>/gc-release-build/<sha8>"`, and run `python3.11 scripts/pad/pad <your copy>`.
That is the release's own build, which `release-rows` left there, written out in full (`build` takes no `~`): on the Mac,
`pad-out/build` holds the Linux build that sandbox rows push. If the folder is gone: at the release tag,
`cargo build --release --locked -p goalcup -p goalcup-verify`, copy both from `target/release` into it, and `git rev-parse HEAD > <it>/commit`. Without
`where = "here"` the row runs in the sandbox image, on the build pinned there, not the new one. On the Mac, a row for one installed build sets `versions = ["<v>"]` and `here_path = ["<dir of that install's bin>"]` (absolute, put first on PATH for that run only). Amp has no pad key (`not_verified = "no key"`): install the build by hand
and run it as in [Amp section 1](harnesses/amp-cli.md#1-run-one-prompt-in-chat-mode-first).

| Outcome | Do |
|---|---|
| It records fine | Nothing to announce. |
| The wire records fine but the native reader drifts | Note it and verify again after the event. The raw wire record is the evidence. |
| The model is unreachable or a prompt blocks | Publish the downgrade line on the event page: the `install` line of the last verified build. |

Never disqualify or refuse an entry on a version. Find the affected entries by `connector` and `harness_version`
in the `start` event, then flag them; a start whose version could not be read has `harness_version` null.

## Bad days

Recording on the participant's machine never waits on the server, so a server problem costs upload time, not
data. The deadline stays on the server's clock; no switch moves it, and each `goalcup` client also stops on
its own clock. No error answer stops a run or ends its upload: only a `200` heartbeat answer with `stop` does,
or the client's own count to the deadline. Fix the server and the runs catch up.

| Symptom | Do |
|---|---|
| A bad deploy, or anything you cannot explain | Switch maintenance on with `npx wrangler deploy --var MAINTENANCE:on` from a clean checkout of the commit that is live now ([steps](../server/worker/README.md#maintenance-on-and-off)); do not edit `wrangler.toml`. Every call but `GET /v1/health` and `GET /v1/connectors` answers `503 maintenance` with `Retry-After` (default 300 s), clients back off, and the cron pauses. Any deploy during maintenance must repeat `--var MAINTENANCE:on`, or maintenance ends. Then fix forward, and switch it off by a deploy without the flag. It blocks new starts too: there is no separate pause. |
| A deploy answers runs `401`, `404` (a lost route), `410`, `413` or anything else it should not | Runs keep recording and ask again with backoff; none stops. After repeated refusals the participant's terminal and `goalcup status` say the server refuses this run and that goalcup keeps trying. Hotfix, or roll back to a 1.0 version ([Rollback](../server/worker/README.md#rollback)); the uploads catch up by themselves. |
| Supabase is down or read-only | The Worker answers `502 upstream_error`; `goalcup` retries for as long as the run lasts. Nothing is lost. Optionally switch maintenance on for a clean `503`. The cron catches up when Supabase is back. |
| R2 is down | Chunk puts answer `502`; same as above. A retried chunk is safe. |
| GitHub is down or rate-limits | Opens answer `502`: the client retries for 15 minutes, then `goalcup start` stops and the participant runs it again. The cron retries the judged commit (the last push to the default branch at or before `ends_at`) each tick for 48 hours; the `ended` mail waits an hour and 5 minutes for it, then goes without it. A repository `404` is retried for an hour before it is kept as `none`; an activity API that fails for an hour falls back to the branch's last commit dated at or before `ends_at`, then to `commits/HEAD`. Those runs are flagged `final_head_fallback`: check them by hand (commit dates can be set by the agent, and the head may include late pushes). A `401`, a `429`, a `403` with no calls left (`x-ratelimit-remaining: 0`) or a `403` with a `retry-after` header (a secondary rate limit) is never kept: the run is asked again each tick. Any other error status from the repository or `commits/HEAD`, a `403` with calls left and no `retry-after` among them, is retried for the hour, then kept as `none`, flagged `final_head_fallback`. Check that `GITHUB_TOKEN` is set and valid: the cron logs `WARNING: GITHUB_TOKEN is not set` without it. An open that GitHub fails logs `github-open <status> ratelimit-remaining=<n>`, with `unreachable` for the status when GitHub did not answer; a `401` there means the token is no longer valid, and every competition start fails until it is replaced. |
| Many `429` on the device flow (a venue sharing one address) | Raise `DEVICE_START_PER_MINUTE`, `DEVICE_POLL_PER_MINUTE` or `DEVICE_TOKEN_PER_MINUTE` in `wrangler.toml` and deploy. A member's starts that ask GitHub (6 a minute) and heartbeats (60 a minute) have fixed limits in `src/ratelimit.ts`. Every device call, checked start and heartbeat answers `500 misconfigured` if the `DEVICE_LIMITER` binding or `RATE_LIMIT_KEY` is missing. While the limiter cannot be reached (log line `the rate limiter failed for <scope>; letting the call through: <message>`), every limited call is let through: device starts (`POST /v1/device`), device token polls (`POST /v1/device/token`), checked starts and heartbeats. Each device start inserts one device request row, and each checked start makes up to 2 GitHub calls (the repository, then its commit list). A flood from one address that overloads the limiter is let through the same way. Each refused call logs `rate-limited <scope>` (`start`, `poll`, `token`, `open` or `beat`). |
| `500 misconfigured` on any call | Read `npx wrangler tail`; the detail is in the log, never in the answer. Usual causes: a missing secret, `APPROVAL_URL`, a test-only variable set in production. |
| A participant cannot approve a run | The website needs the current terms accepted (`403` or a message on the approval page). A start outside the window is `403` too, and so is a client older than `MIN_COMPETITION_VERSION` (the answer carries an install line). |
| A participant's run shows `incomplete` | Its last piece did not arrive within 24 hours of the end. It is judged on what arrived. Nothing to repair. |
| A participant lost their machine mid-run | `goalcup continue` works only on the machine that started the run (it needs that run's saved approval). On another machine nothing continues; the run ends at its deadline with what was uploaded. |
| A participant's recording is off but their agent still runs | `goalcup recover` on the same machine restarts the recorder in place on the same port, never touches the agent, and the time between is a gap. It refuses if the agent has exited (then `goalcup continue`) or the part is sealed. After it, `goalcup seal` and the deadline seal the part but leave the agent running. No server action; the `silence` email (no heartbeat for 20 minutes) already told them. |
| Wrong run is the main run | An account has one main run; a later competition start replaced it. `GET /v1/runs/{id}` on the first shows `ends_at` = the second's start. This is by design. |
| Emails are late | The cron hands at most 200 to the website's email queue each 5-minute tick, oldest first, and the backlog drains by itself. If none arrive, look for `tick claimNotices:` in `npx wrangler tail`, then at the website's email queue. |
| A secret leaked (Supabase, GitHub, Cloudflare) | Revoke it at its provider, create a new one, `npx wrangler secret put` it, deploy. Treat the old value as public. |
| A bad client release | Run `gh release edit <previous tag> --latest`. If `MIN_COMPETITION_VERSION` was raised to the bad version, lower it by pull request and deploy ([steps](../server/worker/README.md#set-the-minimum-competition-version)). Email the participants who installed it. |
| A security advisory against a crate the shipped binaries link | Run `cargo update -p <crate> --precise <version>`, run the release rows ([Release rows on the Mac](#release-rows-on-the-mac)), then release ([Releasing](#releasing)). |

**A bug in goalcup during the event.** The owner finds the open runs it hits by `tracer_version` on each run's
newest row in `goal_cup_tracer.entries` (a read-only SELECT; no API shows it). Fix it on `main` and
release as [Releasing](#releasing) says: a change under a `GUARDED` path in `scripts/pad/table` needs the
[release rows](#release-rows-on-the-mac) again first, about 3 hours on the Mac. Such a release never
renames a connector's `native` row that a `[usage]` reader reads, or else keeps the old row in
`readers`, so the verifier still reads the earlier release's records. Then tell the
affected participants by email and on the event page: run `goalcup seal` from another terminal,
install the fixed build with the install line, then `goalcup continue` in the same project folder;
the deadline stays. A harness whose connector has no `resume` starts a new conversation there and
loses the agent's context, so say so. Raise `MIN_COMPETITION_VERSION` to the fixed release for new
starts; it does nothing for open runs, because `continue` is not checked (D70).

## Releasing

The version is written once, in the workspace `Cargo.toml`. In order:

1. If `origin/main` lacks the version, `sh scripts/release.sh prepare <x.y.z>` opens the version pull
   request; merge it under the `main` ruleset.
2. In a build box, run `sh scripts/gate.sh full` on the merged commit ([README, The gate](../README.md#the-gate)).
   CI (`.github/workflows/ci.yml`) runs `sh scripts/gate.sh fast` in its parts on pull requests into `main`
   and pushes to `main`: `lint`, `rest` and `rust` in three nextest shards, behind
   one required status, `check`, green only when all of them passed. There is no scope step.
3. `sh scripts/release.sh tag <x.y.z>` fetches, checks that `origin/main` has the version, runs
   `scripts/pad/table --release-check` on that commit, refuses the tag if it fails, then tags that commit
   and pushes only the tag.
4. The tag starts `.github/workflows/release.yml`, which builds the three targets and publishes the release.
   Check the release and the installer on a clean machine; layout and options are in
   [packaging/README.md](../packaging/README.md).
5. Then the owner deploys the Worker ([Deploy](#deploy)). Raise `MIN_COMPETITION_VERSION` only after the
   release is published and `releases/latest` serves it.

The binaries are unsigned and not notarized. Participants install with one command, given in
[packaging/README.md](../packaging/README.md).
