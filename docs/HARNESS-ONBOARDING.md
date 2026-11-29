# Adding a harness

The test pad is the one way a harness gets a tier; a facts sheet alone is also a complete
contribution. A harness is data, a connector file and a pad file, and the pad runs it and prints
one table. Nothing is copied here:

- [The skill](../skills/adding-a-capture-harness/SKILL.md): the steps, for you or your coding agent.
- [Reviewing a connector pull request](../CONTRIBUTING.md#reviewing-a-connector-pull-request): the checklist.
- [CONNECTOR-SCHEMA](CONNECTOR-SCHEMA.md): every key of a connector and the rule that refuses it.

An agent loop you wrote yourself needs no connector: see [its page](harnesses/homemade-cli.md).

## Check first

Before you write a connector, read the harness's facts sheet in [harnesses](harnesses/README.md).
It says what the harness signs in with and what goalcup cannot record or stop. The usual blocker is
a harness with no way to make its model calls go through the recording proxy.

A key reaches the harness in one of three ways, and all three fit. A login (a login command, or
the macOS Keychain) or a key file in the harness's config home is made in `goalcup setup`, which
opens the harness in its isolated home and prints that home's path. A key the harness reads from an
environment variable is exported in the terminal that runs `goalcup setup`, `start` and `continue`:
the harness gets that terminal's environment
([what goalcup changes in it](HARNESS-SETUP.md#what-goalcup-sets-at-launch)). A key-only harness
with no login command takes either the file or the variable; its sheet's section 5 says which.

## Do I need a core change?

A core change is needed when the pad refuses a connector with the reason of a closed rule. Those
rules are listed in
[CONNECTOR-SCHEMA](CONNECTOR-SCHEMA.md#load-checks), which names every refusal. Never spell around a rule.
Open an issue that names the rule and links your facts sheet, and write no connector until a
maintainer lands the change as a separate core pull request with a [DECISIONS](DECISIONS.md) entry.
