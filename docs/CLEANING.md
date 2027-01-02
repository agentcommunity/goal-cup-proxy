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
   length ([Masks](RECORD-FORMAT.md#masks)). It looks for each value as plain text, JSON-escaped
   up to three times over, base64 (also in the URL-safe alphabet) and percent-encoded: encoded
   twice, and once as `encodeURIComponent`, `encodeURI`, Python's `quote` and a form write it.
   JSON-escaped includes the forms of writers that escape more than JSON asks: `/` as `\/`, and
   `< > & = ' " +`, the backtick and non-ASCII letters as `\u003c`. Of these, `/`,
   `< > & = ' " +` and the backtick are found escaped up to twice.
   A value that stands right after one `\` and starts with `n`, `r`, `t`, `b`, `f` or `u` is
   replaced together with that `\`. In JSON the two are an escape (`\n` is a line break); in
   other text the `\` belongs to a path or an account (`CORP\nat`), and the bytes do not tell
   which. So with the login name `nat`, a line break and `at` in JSON are replaced too.
3. **Check.** It runs the [checks](#checks-before-a-cleaned-copy-is-used). A copy that fails is
   held for a person.

A run that gives more than 100,000 values to replace, or more than 2 MiB of them (an access log
with that many public IP addresses), is not cleaned: no copy is made, and the run stays with the
organizers.

The sign-up list is what every participant gave at sign-up: e-mail address, name, teammates' e-mail
addresses and company name.

| Fact | Detail |
|---|---|
| Rules | Patterns and exact values. No language model reads a record |
| The uploaded record | Never changed |
| The cleaned copy | A second record with the same streams, lengths, order and times |
| Letter case | A name, a login name, a computer name and an e-mail address are found in any mix of upper and lower case. A name with a letter outside `a` to `z` (`é`, `ø`) is found as written, all in capitals and all in lower case |

## What it replaces

| Kind | What is replaced | How it is found |
|---|---|---|
| Secrets | Keys, tokens, passwords, private keys, cookies. A shape that covers the name replaces the name too | The shapes in `connectors/shapes.tsv`, and the cleaner's own: a Google OAuth token and client secret, a PyPI, Docker Hub, SendGrid, Vault and age token, the secret part of a Slack and of a Discord webhook address, a secret access key and a session token beside its name (`aws_secret_access_key`, `SecretAccessKey`, `aws_session_token`: 20 or more base64 characters with a letter and a digit), the value after `Basic` when it is 16 or more base64 characters of `user:password` (and that password in the whole run when it looks like a secret), a line that sets `_auth`, `_authToken` or `_password` of an `.npmrc`, in the file or in a command (the name not right after a letter, a digit, `_`, `.`, `>`, `$` or `@`, as code writes a field, but also after `npm_config_`; a value of 8 or more letters, digits and `+ / = _ . -`, also in quotes, that ends at the next blank, quote or backtick when it stands right after the `=`, and at the end of the line when blanks stand around the `=`; the same value after `config set` and the name; replaced where it stands, and in the whole run when it looks like a secret), a private key block written in base64, on one line or wrapped into lines of one length (a line after the first also behind blanks, a line number of a read tool, `cat -n` or `grep -n`, or one `+`, `-` or `>` of a diff or a quoted line), and the base64 lines right before the `END` line of a private key block, 16 KiB of them at least. A `Bearer` token runs on past its shape over letters, digits and `. _ ~ + / = -`, and a value beside `password=`, `token=`, `secret=` or `api_key=` to the next blank, quote, backtick, `\`, `&`, `<`, `>`, `,`, `;`, `@` or closing bracket, without a last `.`, also where the recorder replaced the first part; every value in three or more `NAME=value` lines in a row (a `.env` file, an `env` listing; a blank line or a `#` comment line between them neither ends the listing nor counts) that is 8 bytes or more and is no shell code (a value that holds `$(` or `${`, as the variables at the top of a script do, and none of the words that follow, in any case), or whose name says it is a secret (`key`, `token`, `secret`, `pass`, `auth`, `credential`, `cookie`, `session`, `private`, `dsn`), replaced where it stands, and in the whole run when its name says it is a secret and the value looks like one; the password of a URL, replaced where it stands, and in the whole run when it looks like a secret; a long token written as the user name of a URL, alone or with the fixed word `x-oauth-basic` as its password; the value of each cookie (`name=value`) of a `Set-Cookie` line, also of cookies joined on one line by `, `, or of a JSON list in text, of a `Cookie:` line (each `name=value` between `;`) and of `curl -b` or `--cookie`, also a value in double quotes, replaced where it stands, and in the whole run when it looks like a secret and reads as a token: 16 bytes or more, or 8 bytes or more with a letter and a digit, and no time zone name (`Europe/Berlin`) or language code (`en_US.UTF-8`). A value looks like a secret unless it is shorter than 5 bytes, starts with `$`, holds `://`, is only digits, is only letters and at most 12 bytes long, or is a word in the cleaner's lists. A listing has three or more names in capitals, or more than half; every line of a listing follows these rules, one with a lower-case name too. In other lines of that form (keyword arguments, JSX props, a unit file) only a value whose name says it is a secret is replaced, and only where it stands. A header of a recorded request or response that masking replaces by its name (`cookie`, `set-cookie`, a name that holds `key`, `token`, `secret`, `password` or `auth`, but not `:authority`, which is the host) and that still holds its value is replaced whole, and its cookies and tokens follow the rules above |
| E-mail addresses | Every address, whoever owns it | The address shape, with a letter or a digit before the `@` (`+@pytest.fixture` in a diff is no address), the domain in ASCII or in letters of another script (`bob@münchen.example`), and ended by its ASCII part when that is a whole domain and a letter that is not Latin follows (`bob@example.com` right before Chinese text); the MD5 and SHA-256 of each sign-up address, as avatar links carry them. An address that starts a piece of a streamed reply at a field the cleaner lists as streamed text is replaced where it stands, and in the whole run when the joined text of the reply shows the same address: a reply cut after `gi` has a piece that reads `t@github.com`. At another field such a piece is replaced in the whole run |
| Sign-up details | The sign-up list of every participant, in every run | Exact values; the part of an address before the `@`, under the rule for a single name below, and not when it is a generic login such as `admin`; name forms such as `jsmith`, `smith.jane`, `JaneSmith`, `SmithJane`, and the name in ASCII letters: accents removed, `ł ø đ` as `l o d`, `æ œ ß` as `ae oe ss`, `ä ö ü` also as `ae oe ue`, an apostrophe straight, curly or left out. A first name or surname of several words (`García López`, `Jean-Luc`) is also searched word by word, with its words glued into one (`GarcíaLópez`, `JeanLuc`), and in the name forms with each of these. A full name typed into one field is a first name and a surname: its last word is the surname. A company name is also searched without the legal forms it ends with (`GmbH`, `Inc.`, `& Co. KG`), then with the punctuation between its words and without it (`Acme & Sons`, `Acme Sons`), word by word, and, when one of its words is searched alone, with its words glued or joined by `-`. What is left of a name of common words only (`The Agent` of `The Agent Company`) is not searched, and the private report names it. A form written as one word (`jsmith`, `JaneSmith`), a word of a name and a word of a company name follow the rule for a single name below |
| Your machine | Login name, computer name, the real name of your user account, machine and boot ids, public IP addresses (IPv4 and IPv6), network card addresses (all `ff` and all `00` are kept) | Home paths written with `/`, `\` or `-` (also under `/var/home/`, `/usr/home/` and `/export/home/`), shell prompts and the `USER`, `LOGNAME` and `USERNAME` lines of a listing give the login name. The login name in `id` output (`uid=1000(<login>)`, a user id from 500) is replaced where it stands, with the name of its group and of each of its groups that equals it, and everywhere only when one of those places shows it too. A user line of `/etc/passwd` (`<login>:x:<user id>:<group id>:<name>:<home>`, with its shell or cut after the home folder) gives the real name when its user id is 500 or more, its shell is none of `nologin` and `false` and the name is not the login name itself. Under a generic login name (`ubuntu`, `admin`) the name is the image's unless one of its words is a person's: no common word, no generic login name, no name on the cleaner's list of names that are not a person, and none of `PostgreSQL`, `Linux` and `EC2` (`Cloud User` and `Mark Brown` stay, `Mira Quellborn` is replaced). The name is replaced as written (a single word under the rule for a single name below). The `Machine ID:` and `Boot ID:` lines of `hostnamectl` give those ids. The login name is replaced everywhere, from 3 letters and as a whole word (`_`, `-`, `.` and `/` end a word, so `kai_score` becomes `***_score`). A login name with `.` or `_` is also replaced with `-` in their place, as the `-` form of a path writes it. A generic one such as `ubuntu` is kept. A common word or a short code word in the cleaner's lists, and a login name that is an agent's or a company's name, is replaced only where it was found (its home path, prompt or line), and the private report names it. Shell prompts, `uname -a` output, the `Static hostname:` line of `hostnamectl` and the `HOSTNAME` and `COMPUTERNAME` lines of a listing give the computer name, under the same rule for a common word and an agent's or a company's name. So does the comment `<login>@<name>` at the end of an SSH public key line or after a key's fingerprint, when the run has shown that login name before and the name holds no `.` (a last `.local` is left out). Four numbers with dots are a version number and no IP address right after `==`, `>=`, `<=`, `~=`, `!=`, `^`, `v` or `V`, or the word `version` and blanks, `:` or `=` (`version: 17.0.9.1`); right before a letter, a digit, `-`, `+`, or `.` and a digit (`1.2.3.4-5ubuntu1`, `203.0.113.7-web`); and when the last two numbers are `0` |
| Git identity | Author and committer names and e-mail addresses | `git` output (also `git blame --porcelain`), git settings, `Co-authored-by` and `Signed-off-by` lines. A name of two or more words is also replaced in the name forms of a sign-up name, built from its first and its last word, and its last word alone under the rule for a single name below. Not a name whose first and last word are both common words (`Test User`, and so the person `Mark Brown`) or that holds the word `bot` (`Build Bot`), and only the first 500 names of a run: such a name is replaced as written, and `mbrown` and `Brown` alone stay. The private report names each name of the first kind |
| Author lines | Names in copyright lines and package author fields | Copyright lines (`Copyright (c) 2026 Name`, `© 2026 Name`, `(c) 2026 by Name`, `Copyright [2026] [Name]`); the `author` field of a package manifest, on one line or over several, also as a read tool numbers its lines; the `authors`, `contributors` and `maintainers` lists; `__author__`; `@author`; `MAINTAINER`; `author:` or `maintainer:` before two to four capitalised words, when no letter stands before it on its line (blanks, a line number, the mark of a list, a comment, a diff or a quoted line, a table cell) or only the `<file>:` or `<file>:<line>:` of `grep` output; `<developer><name>` in a `pom.xml` |
| Model account | Account, organization, device and installation numbers, plan, credit balance, usage limits, and the number and names inside an `account` or `organization` object. A number in a JSON body (a balance, a usage figure) becomes zeros of its old length: `12.50` becomes `0` and four spaces, `1.25` becomes `0.00`, and a sign and the `e` of an exponent stay (`-0`, `0e0`); a header value becomes `*`. An id of 16 bytes or more is replaced in the whole run, also the account and device number inside a `user_id`; a rate-limit header value, a plan or tier word and a string inside a `rate_limits` or `oauthAccount` object are replaced where they stand only. A field of the list is replaced in everything the model provider or the harness sent back, also in a tool call the model writes and in a tool result a session file holds | The cleaner's field list per harness and model provider |
| Identifying keys | SSH and GPG public keys and their fingerprints | The key shapes; fingerprints (`SHA256:` and `MD5:`) in `ssh` and `gpg` output and in git settings |
| Cloud accounts | Cloud account numbers, private network names such as `*.ts.net` | An AWS account number in an ARN and in the address of an ECR registry or an SQS queue; an Azure `tenantId` or `subscriptionId` in JSON, and the id after `/subscriptions/`; a name that ends in `.ts.net` |
| Payment numbers | Card numbers and IBANs | The number shape with a valid check digit. A card number starts with the digits of a card network (Visa, Mastercard, American Express, Diners Club, Discover, JCB, UnionPay, Mir, and Maestro with the first digits 50, 56 to 58, 63 or 67). Written in groups of four digits, it is no card inside a row of numbers: a group of exactly four digits with the same separator stands right before it and right after it, or two such groups stand on one side (`3000 3001 5173 5432 6379 8000`). A group after it that starts a card of its own does not count. The digits after or before a decimal point (`0.4111111111111111`) are no card number. A card number or IBAN found once is replaced in the whole run, also inside a longer number |
| Profile links | LinkedIn profile addresses | The address shape |
| Unreadable content | Images, audio, documents, binary messages, harness database copies, blobs only the model provider can read | Replaced whole: no rule can read them. Found as the base64 data, 8 characters or more, of a `data:` address; a content field of the cleaner's field list, or an item of a list with such a name, that holds 64 or more base64 characters, among them an upper-case letter, a lower-case letter and a digit; any run of 1,024 or more base64 characters in a stream (letters, digits and `+ / = _ -`: a run of hex digits, of digits or of a path with no other character is one); a binary WebSocket message; a stream whose first recorded piece (up to 4,096 bytes) holds a NUL byte or is not UTF-8 |

Names that are also words follow one rule:

| Name | Replaced |
|---|---|
| A full name | Always |
| A name of several words found in a git line, a git setting or an author line, each word a common word, one of them in lower case or one of `the an of for and to in on by with from at my our your` (`The Team`, `last updated`) | Only where it was found. The private report names it. A name of common words in capitals only (`Mark Brown`) is replaced everywhere as written; found as a git name it gets no name forms (the row Git identity) |
| A first name, surname or company name alone, a word of one of them, the last word of a git name | Only as a whole word, and only when it is not a common word in the cleaner's word list. The private report names every name it skipped |
| A name on the cleaner's list of names that are not a person (an agent's or a company's name), a name beside an address whose part before the `@` is `noreply` or `no-reply`, a one-word name in a copyright line. A name beside a personal `<account>@users.noreply.github.com` address is a person's and is replaced | Never. The private report names each |

## What it keeps

| Kept | Reason |
|---|---|
| Your GitHub account name inside a GitHub address (`github.com/<account>`, `git@github.com:<account>/<repository>`), the repository address and commit hashes. Anywhere else the account name is replaced when it equals a value in [What it replaces](#what-it-replaces). A secret, an SSH or PGP key, a cloud account number, a payment number, or the hash or base64 form of an e-mail address written inside the address is replaced | The run stays linked to its public repository |
| The prompt, replies, commands, code and file contents that match no rule | They are the run |
| Times, counts and the IDs of model requests, sessions and subagents; the model provider's message and request numbers | The run reads in order, request by request |
| Time zone and language settings | They show when and how the agent worked |
| The name of your harness where the recorder itself wrote it: a harness id of `connectors/` in the `connector` field and a harness program name in the `program` field of a recorder event. Anywhere else the word is replaced when it equals a value in [What it replaces](#what-it-replaces) | The session files are read by harness |
| Host names the agent connected to, except private network names | They show what the agent used |
| Phone numbers | Not searched: digit runs in code look like phone numbers |

## What it cannot find

- A person's name in ordinary text, unless it is in the sign-up list or a git line.
- What you type about yourself or your employer.
- Other people's details in what the agent read: mail, calendar, chat, customer records, files
  outside the workspace.
- A secret with no known shape and no name beside it.
- The middle of a private key block longer than 30,000 bytes: the shape reads 15,872 bytes from
  its `BEGIN` line, and the lines before its `END` line are read 16 KiB back at least.
- The rest of a value beside `password=` or `token=` from a `@`, `,` or `;` in it.
- A secret written beside its name outside a `NAME=value` listing of three or more lines, when its
  shape is not in the list: YAML, INI, JSON, one `export` line.
- A first name, surname, company name or part of an address before the `@` of under 5 bytes on
  its own (it is still replaced inside the full name and the address), and a login name under 3
  bytes outside its home path.
- A name of an author line in another form than the line gives it: its surname alone, another
  order. A git name and a sign-up name are replaced in their forms.
- The name after `author:` or `maintainer:` when a letter stands before it on its line: in a
  sentence, in YAML written on one line (`{title: Notes, author: <name>}`).
- The computer name, when no place in the row "Your machine" shows it: the output of `hostname`
  or a log line alone does not.
- The display name of the computer, as the settings of macOS write it (`Jane’s MacBook Air`),
  apart from a name in it that is replaced everywhere.
- A card of a network that the row "Payment numbers" does not name, a Maestro card with other
  first digits than that row gives, and a card written in groups of four digits inside a row of
  numbers as that row describes it (`1042 4111 1111 1111 1111 2029`).
- A public IP address that the run shows only where the row "Your machine" reads four numbers
  as a version number (`ip.addr==203.0.113.7`, `grep '^203.0.113.7 '`, `203.0.113.7-web`).
- A secret in a line of a listing whose value also holds `$(` or `${`, when neither the name nor
  the value holds a word that names a secret (`CURL_OPTS="-u admin:<password> ${EXTRA}"`).
- A secret beside its name, a URL's password or the password inside a `Basic` value, that is a
  plain word, a number or shorter than 5 bytes, where it is written again: it is replaced where
  it stands only.
- A cookie's value that does not read as a token (under 8 bytes, or under 16 bytes with no letter
  or no digit), where it is written again: it is replaced where it stands only.
- Account details inside text that quotes a JSON reply.
- The display name and the role of the model account in a harness settings file written one
  field a line (`displayName` in `.claude.json`): no line shows the `oauthAccount` object it is
  in. A display name that equals a sign-up name is replaced as that name.
- A value the agent rewrote: spelled out, split, translated or summarized.
- A value a streamed reply delivers in pieces, when the reply sends 64 or more other fields
  between two of the pieces.
- A value in one of two texts a reply streams in turns, when no field named `index`, `item_id`
  or `itemId`, or with a name that ends in `_index` or `Index`, tells the two texts apart.
- A value a streamed reply delivers in pieces that are no JSON strings of their own line, event
  or message: plain text, JSON written over several lines, a JSON array sent one item a line.
- A value a streamed reply delivers in pieces under different field names (`start.note`, then
  `more.note`).
- Where a streamed text begins with equal pieces (`ha`, `ha`, `ha`): a value that starts before
  the last 16 of them or before their last 4 KiB, or that starts in them and runs on for 16 KiB
  or more.
- An e-mail address in a form the address shape does not read: its `@` as an HTML entity
  (`&#64;`), a part before the `@` in quotes, `name(at)domain`, and an address the run shows only
  inside base64.
- Who you are, from your GitHub account: your profile and public commits show what you put there.
- Which account made a request, for the model provider: it can match message numbers, text and times
  to its own logs.
- Base64 content wrapped into lines (`base64` prints 76 characters a line) outside a `data:`
  address and the listed content fields: each line is a run of its own, under 1,024 characters.
- Base64 content that a stream delivers in many small pieces (a reply streamed as text): it is
  replaced in the next request, where it stands whole.
- A binary file whose first recorded piece holds only text: the file is read as text, not
  replaced whole.
- Account fields and content fields after the first 1 MiB of one JSON text (a long request
  body), and all of them in one streamed event or WebSocket message of more than 1 MiB: a value
  of 16 bytes or more is still replaced when a shorter text of the run shows it.
- A single value of 32 KiB or longer where the cleaner's reading of a long stream moves on to its
  next 256 KiB.
- A value cut in two by a gap in the recording.

So:

1. Prepare your keys and your machine as [RULES](RULES.md#goal-cup-proxy-auth-and-privacy) says.
2. Connect mail, calendar or chat to the agent only if you accept their content in the record.
3. Set your GitHub profile and your commit e-mail address to what you accept as public.

## Checks before a cleaned copy is used

| Check | Passes when |
|---|---|
| Planted test | A test record holds a made-up person and made-up keys in each form of step 2, and the cleaner leaves none of them. No real record is cleaned before this passes |
| Same shape | Every stream has the same length, order and times as in the uploaded record. Every byte that differs in a stream, or in a text value of `meta` or an event, is `*`, or belongs to a replaced number (`0` and spaces). A text that is a JSON object or array in the uploaded record (a line of a stream, an SSE event, a WebSocket message, `meta`, an event) is still JSON. Nothing else differs but what the format needs: MASK records, the list of rule names and the links |
| Second scan | `goalcup-verify secrets`, with the values the cleaner always replaces as `--known`, reports no `known_hits` and no `shape_hits` in the cleaned copy. A hit holds the copy for a person |
| Twice | Cleaning a cleaned copy changes nothing |
| Report | Each run has one: the count per rule, the share of stream bytes starred (`starred_share`) and the same share without what `clean_unreadable` starred (`starred_share_text`), the names skipped, the finds per rule label (`finds_by_row`) and each word and each phrase (a full name, a company name of several words) of the sign-up list that was searched, with its hits in the run (`signup_words`), these three in the private report, the cleaner's version, the rule set it cleaned with (`rule_set`: 12 hex digits of a hash over its word lists, its field list, `connectors/shapes.tsv` and its patterns) and the last link hash of each entry of the uploaded record. The cleaner holds a run it had to cut to stay within its memory. A person compares `starred_share_text` across runs and holds a run with far more or far fewer stars than the others |
| Sample | A person reads a sample of cleaned copies before any is used, and again after each rule change |
