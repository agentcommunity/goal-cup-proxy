# Scripts

What is here, who runs it, and whether the gate or CI runs it. "The gate" is
`sh scripts/gate.sh fast|full`, and CI is `.github/workflows/ci.yml`: what each runs is in
[README](../README.md#the-gate). "Release CI" is `.github/workflows/release.yml`, which runs
on a tag. "By hand" means nothing runs it for you. The header of each script has its options.

| Script | What it does | Who | Run by |
|---|---|---|---|
| `gate.sh` | `fast`: format check, clippy, intra-doc links, the Rust tests and doctests, the Worker tests, the client against the real Worker (`upload_worker`), the SQL scenarios (when `initdb` is found; CI sets `PG_BIN`, so a missing `initdb` fails there), the script tests below, `check-links.py`, a check that no tracked file holds a personal path. `full`: fast, then every `#[ignore]` test except `by_hand_*`, the release build and a check that no test hook is in it. | developer, build box | by hand; CI runs `fast` |
| `check-links.py` | Fails on a broken relative link or anchor in the Markdown files. | developer | `python3 scripts/check-links.py`; the gate |
| `fetch-run.sh` | Rebuilds a run's trace from the server's copy (checks each chunk's SHA-256) so `goalcup-verify` can judge it. Needs the organizer's read-only credentials. | organizer | by hand; the pad's `fetch` step |
| `release.sh` | `prepare` opens the version pull request; `tag` runs the pad's release check, then tags what `main` holds. | maintainer | by hand |
| `package-release.sh` | Packs one release tarball (`goalcup`, `goalcup-verify`, licences) for one target. | release | release CI |
| `third-party-licenses.py` | Writes the third-party notices the tarball carries; stops on a licence not allowed. | release | `package-release.sh` |
| `smoke-release.sh` | Smoke-tests one tarball with an empty environment: versions, the shipped reader on the worked example, no test hook. | release | release CI |

## The test pad (`scripts/pad/`)

The pad runs a real harness in a sandbox box against the staging Worker, a local one or none, and
decides whether the record is right. It is also how a harness is added. Nobody but a maintainer
or a harness builder runs it; neither the gate nor CI nor release CI does. In a sandbox it needs
the sandbox and model keys from the environment (names only in `pad.toml`); with `where = "here"`
it copies each model key from `~/.pad-keys/<key name>` (mode 0600, outside the checkout).

- `pad <settings file>` (a file from `runs/`): walks the steps of one run, a limit on each, always cleans up, prints one table. Exit 0 every row PASS, 1 any FAIL, 3 any INCONCLUSIVE.
- `pad-run <run dir> <step>`: the half that runs inside the box, one step at a time. It prints no key.
- `check.py <run folder>`: reads the JSON a run left, maps it to checks C1 to C6, writes `row.json` and `report.txt`. It never runs `goalcup-verify`.
  During a release round, an agent does not change `check.py` or `table` to turn a result into a pass: it reports the result, and only the owner approves a change to a check.
- `table`: lays each `row.json` under `pad-out/` over the committed rows in `pad-rows.jsonl` (a re-checked row replaces its copy; the rest are kept), then writes `connectors/tiers.toml`, `pad-rows.jsonl` and `PAD-RESULTS.md` (both in `scripts/pad/rows/`). `table --release-check <commit>` exits 0 only when the release rows hold for that commit and nothing in `GUARDED` (what the core rows ran; see `table`) has changed since theirs; another connector, the contributor skill or the Worker source does not count. `release.sh tag` runs it first.
- `release-rows`: the owner's release rows on the Mac in one command (`--only <chain>`, `--dry-run`): [OPERATING](../docs/OPERATING.md#release-rows-on-the-mac). `selftest` runs the offline controls the pad must pass before it is trusted. `canary` names a harness build no pad row has verified (`--only <id>`; exit 1 a new build). `exec/` holds the scripts the release rows run in the box.
- `sbx.mjs` is the one place that talks to the sandbox service; `pad.toml`, `harnesses/`, `prompts/`, `runs/` and `image` are its data.

## Tests of the scripts

Unit tests with stubs and no network. The gate runs every test below, so CI does too.

| Test | Tests |
|---|---|
| `test_install.py` | `packaging/install.sh` (checksum, target, rollback; an install never asks a running goalcup) |
| `test_fetch_run.py` | `fetch-run.sh` |
| `pad/test_pad.py` | The pad: key files, no key in any argument or file, pane replacement, cleanup, `check.py` crash rows (Python 3.11 or later) |
| `test_gate.py` | `gate.sh` (its steps and options) |
| `test_check_links.py` | `check-links.py` |
| `pad/test_*.py` (others) | The other pad tests: the canary, the harness version reader, `release-rows`, `release.sh`, `table` |
