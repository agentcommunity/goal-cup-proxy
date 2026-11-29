# Contributing

How do I send a change to Goal Cup, and what will a maintainer ask for? For outside contributors
and their agents.

Harness connectors are data contributions. Bug fixes, docs and tests are welcome too. Open an issue
first for anything large. Read [AGENTS.md](AGENTS.md) once: its rules bind people and agents alike.

## From fork to pull request

The upstream repository is `https://github.com/agentcommunity/goal-cup-proxy.git`. Every pull
request targets its `main` branch. Fork it under your own account, then:

```
git clone https://github.com/<your-account>/goal-cup-proxy.git
cd goal-cup-proxy
git remote add upstream https://github.com/agentcommunity/goal-cup-proxy.git
git fetch upstream
git switch -c <topic> upstream/main
# edit, then check it (The gate, below)
git add <each file you changed>
git commit -m "<area>: <what changed>"
git push -u origin <topic>
```

Open a pull request from `<your-account>:<topic>` into `main` and fill in the template. Keep a PR
to one concern. Never paste a credential, token or real transcript into a PR, issue or comment; if
you did, say so privately ([SECURITY.md](SECURITY.md)) and rotate it.

## License and who answers for a PR

Contributions are accepted under the [Apache License 2.0](LICENSE) (section 5). No DCO sign-off is
required (D47). Coding agents are welcome, but a human opens the PR, states in it that they read
the whole diff, and answers review questions. A `Co-Authored-By:` trailer says what an agent wrote.

## The gate

What each tier runs and what it needs is in [README, The gate](README.md#the-gate). CI runs the
fast tier on every pull request, with no secret, and blocks the merge until it passes; a release
passes the full one:

```
sh scripts/gate.sh fast
sh scripts/gate.sh full   # before a release
```

A local run is not required. If you ran one, paste its last line (`gate <tier>: PASS in <N>s` or
`FAIL`), the platform and the Rust version in the PR. A connector's offline proof is the skill's
[step 3](skills/adding-a-capture-harness/SKILL.md#the-recipe); a facts-only PR's is
`python3 scripts/check-links.py`. If the gate, yours or CI's, fails in a test your change did not
touch, name that test in the PR: a maintainer fixes core.

## What `main` requires

- A change reaches `main` only through a pull request. No force pushes, no branch deletion.
- One required status check: `check` ([what CI runs](README.md#the-gate)). On a first-time fork PR it
  may show pending until a maintainer approves the workflow run (GitHub's default).
- Checks are strict: update your branch by merging upstream `main` into it, and push.
- One approving review. Paths in [`.github/CODEOWNERS`](.github/CODEOWNERS) (connectors, masking,
  the record format, the pad and its skill, packaging, the server, `.github/`, `SECURITY.md`,
  `docs/CONNECTOR-SCHEMA.md`, `docs/DECISIONS.md`) need a code owner's approval. A new push dismisses earlier approvals. All
  review conversations are resolved before merging.
- While `@nembal` is the only maintainer, the repository admin role may merge its own PR without a
  second approval (a ruleset bypass), by policy only with `check` passing. That is not independent
  review, and such a PR says so. Outside PRs get no exception.

## Adding a harness

A harness is data: no `.rs` file, no test, no decoder. [The skill](skills/adding-a-capture-harness/SKILL.md)
is the one recipe, for you or your coding agent: which case is yours, the checklist of files, and
the test pad run. A maintainer acknowledges a connector PR within 7 days, which is not a promise to
merge, and reruns the pad on staging; a pass gives the tier. The Edition 01 cutoff:
[RULES](docs/RULES.md#timeline).

A new rule that connectors cannot express (D42, D84; [when](docs/HARNESS-ONBOARDING.md#do-i-need-a-core-change))
is a separate core PR with a `docs/DECISIONS.md` entry. Pad results are synthetic: they say
"recorded in a test", not "works for every user". Never commit a real trace, a key, `pad-out/` or
`target/`, and read any fixture by eye first.

### Reviewing a connector pull request

A connector is trusted data compiled into every build, so a code owner reads each field. Check:

- the connector sets no base URL and no endpoint setting;
- no proxy or CA variable appears outside `ca_env`;
- `env` holds no key, token or user path, and no variable that names a command, hook or host;
- `secret_files` covers the harness's key files, and no `native` row copies a file that holds
  keys, tokens or a search index;
- every host added to `connectors/model-hosts.toml` has a vendor doc link, and is a model host,
  not a registry or an unrelated service;
- the contributor's pad row, from a run of any installed version (the pad records it), meets the
  skill's bar; or the PR says "no row" (no pad key), and the connector can merge as `not verified`
  ([the checklist](skills/adding-a-capture-harness/SKILL.md#the-checklist)); a maintainer's pad
  run on staging sets the tier;
- the PR holds no `.rs` file and no real trace.

## Maintainer-owned files

`TODO.md` and `docs/DECISIONS.md` are maintainer-owned. They conflict on every merge, so do not
edit them in an outside PR. Put proposed text in the PR description and a maintainer lands it.

Report vulnerabilities privately ([SECURITY.md](SECURITY.md)). Everyone follows the
[Code of Conduct](CODE_OF_CONDUCT.md).
