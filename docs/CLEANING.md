# Cleaning: what happens to your record after the run

For a participant. After the event the organizers run one program, the cleaner, over every uploaded
record. It writes a cleaned copy in which the secrets and personal details it finds are stars. This
page is the rule the cleaner is built to. The cleaner's code is not in this repository.

## Two steps

| Step | When | Where | What it hides |
|---|---|---|---|
| Masking | During the run, before anything is saved | Your machine, inside `goalcup` | Known secret shapes, login headers, your project's GitHub token: [the guide, section 9](PARTICIPANT-GUIDE.md#9-what-is-recorded-and-what-is-not) |
| Cleaning | After the event | A server the organizers run for this job only | Everything in [What it replaces](#what-it-replaces) |

Masking sees each piece of a stream as it passes and cannot wait. Cleaning reads the whole run, so
it also finds a value that masking saw without its shape.

## How the cleaner works

1. **Find.** It reads the whole run and collects values: by the rules in
   [What it replaces](#what-it-replaces), and from the sign-up list.
2. **Replace.** It replaces every collected value, everywhere in the run, with `*` of the same
   length ([Masks](RECORD-FORMAT.md#masks)). It looks for each value as plain text, JSON-escaped,
   base64 and percent-encoded.
3. **Check.** It runs the [checks](#checks-before-a-cleaned-copy-is-used). A copy that fails is
   held for a person.

The sign-up list is what every participant gave at sign-up: e-mail address, name, teammates' e-mail
addresses and company name.

| Fact | Detail |
|---|---|
| Rules | Patterns and exact values. No language model reads a record |
| The uploaded record | Never changed |
| The cleaned copy | A second record with the same streams, lengths, order and times |

## What it replaces

| Kind | What is replaced | How it is found |
|---|---|---|
| Secrets | Keys, tokens, passwords, private keys, cookies | The shapes in `connectors/shapes.tsv`; every value in `.env`-shaped text and in environment listings; `Set-Cookie` lines in text |
| E-mail addresses | Every address, whoever owns it | The address shape; the MD5 and SHA-256 of each sign-up address, as avatar links carry them |
| Sign-up details | The sign-up list of every participant, in every run | Exact values; the part of an address before the `@`; name forms such as `jsmith`, `smith.jane`, `JaneSmith` and the name without accents |
| Your machine | Login name, computer name, public IP addresses, network card addresses | Home paths written with `/`, `\` or `-`; the login name elsewhere unless it is a generic one such as `ubuntu`; shell prompts and system command output |
| Git identity | Author and committer names and e-mail addresses | `git` output, git settings, `Co-authored-by` and `Signed-off-by` lines |
| Author lines | Names in copyright lines and package author fields | Licence files and package manifests |
| Model account | Account, organization, device and installation numbers, plan, credit balance, usage limits | A field list per harness and model provider |
| Identifying keys | SSH and GPG public keys and their fingerprints | The key shapes; fingerprints in `ssh` and `gpg` output and in git settings |
| Cloud accounts | Cloud account numbers, private network names such as `*.ts.net` | Their shapes |
| Payment numbers | Card numbers and IBANs | The number shape with a valid check digit |
| Profile links | LinkedIn profile addresses | The address shape |
| Unreadable content | Images, audio, documents, binary messages, harness database copies, blobs only the model provider can read | Replaced whole: no rule can read them |

Names that are also words follow one rule:

| Name | Replaced |
|---|---|
| A full name | Always |
| A first name, surname or company name alone | Only as a whole word, and only when it is not a common word in the cleaner's word list. The report names every name it skipped |

## What it keeps

| Kept | Reason |
|---|---|
| Your GitHub account name inside a GitHub address (`github.com/<account>`, `git@github.com:<account>/<repository>`), the repository address and commit hashes. Anywhere else the account name is replaced when it equals a value in [What it replaces](#what-it-replaces) | The run stays linked to its public repository |
| The prompt, replies, commands, code and file contents that match no rule | They are the run |
| Times, counts and the IDs of model requests, sessions and subagents; the model provider's message and request numbers | The run reads in order, request by request |
| Time zone and language settings | They show when and how the agent worked |
| Host names the agent connected to, except private network names | They show what the agent used |
| Phone numbers | Not searched: digit runs in code look like phone numbers |

## What it cannot find

- A person's name in ordinary text, unless it is in the sign-up list or a git line.
- What you type about yourself or your employer.
- Other people's details in what the agent read: mail, calendar, chat, customer records, files
  outside the workspace.
- A secret with no known shape and no name beside it.
- A value the agent rewrote: spelled out, split, translated or summarized.
- Who you are, from your GitHub account: your profile and public commits show what you put there.
- Which account made a request, for the model provider: it can match message numbers, text and times
  to its own logs.

So:

1. Prepare your keys and your machine as [RULES](RULES.md#goal-cup-proxy-auth-and-privacy) says.
2. Connect mail, calendar or chat to the agent only if you accept their content in the record.
3. Set your GitHub profile and your commit e-mail address to what you accept as public.

## Checks before a cleaned copy is used

| Check | Passes when |
|---|---|
| Planted test | A test record holds a made-up person and made-up keys in each form of step 2, and the cleaner leaves none of them. No real record is cleaned before this passes |
| Same shape | Every stream has the same length, order and times as in the uploaded record. Every byte that differs in a stream, or in a text value of `meta` or an event, is `*`. Nothing else differs but what the format needs: MASK records, the list of rule names and the links |
| Second scan | `goalcup-verify secrets`, with the values the cleaner always replaces as `--known`, reports no `known_hits` and no `shape_hits` in the cleaned copy. A hit holds the copy for a person |
| Twice | Cleaning a cleaned copy changes nothing |
| Report | Each run has one: the count per rule, the names skipped, the cleaner's version and the last link hash of each entry of the uploaded record. A run with far more or far fewer stars than the others is held for a person |
| Sample | A person reads a sample of cleaned copies before any is used, and again after each rule change |
