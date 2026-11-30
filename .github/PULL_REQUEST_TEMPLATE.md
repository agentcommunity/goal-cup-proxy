<!-- What does this change, and why? One concern per PR. -->

<!-- Required checks, review rules, the fork-to-PR steps and the gate: CONTRIBUTING.md. -->

## Every PR

- [ ] I, a human, read the whole diff and answer for it. Any AI assistance is disclosed here or
      in `Co-Authored-By:` trailers.
- [ ] Optional (CI runs the fast gate on this PR either way and blocks the merge until it passes):
      I ran `sh scripts/gate.sh fast`; its last line, platform and Rust version:
- [ ] No credential, token, real transcript or trace is in this PR, its commits, or its description.
      Nothing under `target/`, `/pad-out/` or `/harnesses/` is committed.
- [ ] The change sets no model base URL and writes no app-wide config (`~/.claude`, `~/.codex`,
      `~/.hermes`); tests that launch a harness use a private HOME.

## Connector or facts-only PR (skip for other PRs)

Facts only: the sheet, `python3 scripts/check-links.py` passing, and "facts only: <reason>" here;
skip the two items below.

- [ ] Every item of the skill's checklist is done, with step 3's output pasted here:
      https://github.com/agentcommunity/goal-cup-proxy/blob/main/skills/adding-a-capture-harness/SKILL.md#the-checklist
      No `.rs` file is changed.
- [ ] The pad's `row.json` meets [the bar](https://github.com/agentcommunity/goal-cup-proxy/blob/main/skills/adding-a-capture-harness/SKILL.md#the-bar) (the result is INCONCLUSIVE
      with the server off), or this PR says "no row" and why; a maintainer's pad run gives the
      tier. Claim only what passed.
