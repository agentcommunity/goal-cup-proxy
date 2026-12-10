#!/bin/sh
# The test gate (PRD-14 section 8), the same command in a build box and in CI.
#   fast  before every merge into integration, and CI on every push
#   full  fast's steps, every #[ignore] test but by_hand_*, the release build and its hook check;
#         phase exits, before the owner's merge to main, before a tag
#   --part lint|rust|rest   only that part of fast (lint: fmt, clippy; rust: nextest; rest: the others)
#   --partition K/N         with --part rust, run only shard K of N of the nextest tests
#   --list                  print each step's command, one per line, and run nothing
# Every step prints its time; the last line is `gate <tier>: PASS in <N>s` or `gate <tier>: FAIL`.
# No step is skipped and nothing falls back: a skip is a hidden pass.
set -eu

usage() {
    echo "usage: sh scripts/gate.sh fast|full [--part lint|rust|rest] [--partition K/N] [--list]" >&2
    exit 2
}

tier=${1:-}
case "$tier" in
fast | full) shift ;;
*) usage ;;
esac

part=
partition=
list=
while [ $# -gt 0 ]; do
    case "$1" in
    --part)
        [ $# -ge 2 ] || usage
        part=$2
        shift 2
        ;;
    --partition)
        [ $# -ge 2 ] || usage
        partition=$2
        shift 2
        ;;
    --list)
        list=1
        shift
        ;;
    *) usage ;;
    esac
done
case "$part" in
'' | lint | rust | rest) ;;
*) usage ;;
esac
case "$partition" in
'') ;;
*[!0-9/]* | /* | */ | */*/*) usage ;;
*/*) ;;
*) usage ;;
esac
[ -z "$partition" ] || [ "$part" = rust ] || usage
[ -z "$part" ] || [ "$tier" = fast ] || usage

fail() {
    echo "gate $tier: FAIL"
    exit 1
}
trap fail INT TERM HUP

if [ -z "$list" ] && [ "$(id -u)" = 0 ] && [ "${GOALCUP_GATE_ALLOW_ROOT:-}" != 1 ]; then
    echo "gate.sh: do not run the gate as root; some permission tests always fail as root." >&2
    echo "Run it as a normal user, or set GOALCUP_GATE_ALLOW_ROOT=1 to run it anyway." >&2
    fail
fi

cd "$(dirname "$0")/.."
start=$(date +%s)

# want PART: is this part selected (all of them when --part is not given)?
want() { [ -z "$part" ] || [ "$part" = "$1" ]; }

step() {
    if [ -n "$list" ]; then
        echo "$*"
        return 0
    fi
    echo "+ $*"
    t0=$(date +%s)
    "$@" || fail
    echo "  ($(($(date +%s) - t0))s)"
}

py311= # the pad's tests need Python 3.11 or later (tomllib); the build box ships 3.9
if want rest; then
    for py in python3.11 python3; do
        if command -v "$py" >/dev/null 2>&1 && "$py" -c 'import sys; sys.exit(sys.version_info < (3, 11))'; then
            py311=$py
            break
        fi
    done
fi

# initdb found by check-sql.sh's own rule (it starts nothing with --find).
have_initdb() { sh server/worker/scripts/check-sql.sh --find >/dev/null 2>&1; }

if [ -z "$list" ]; then
# Every missing prerequisite of the selected part, named in one line, before any step.
missing=
if want rust; then
    cargo nextest --version >/dev/null 2>&1 || missing="$missing cargo-nextest"
    command -v zstd >/dev/null 2>&1 || missing="$missing zstd"
fi
if want rest; then
    for tool in zstd python3 git npm; do
        command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
    done
    [ -d server/worker/node_modules ] || missing="$missing server/worker/node_modules(npm ci --prefix server/worker)"
fi
if want rest; then
    [ -n "$py311" ] || missing="$missing python3.11(install it, for example: sudo dnf install python3.11)"
    # fast skips the SQL scenarios without initdb on a build box; CI sets PG_BIN, so it never skips there; full never does.
    if [ "$tier" = full ] && ! have_initdb; then
        missing="$missing initdb(install PostgreSQL, for example: brew install postgresql@17, or set PG_BIN=<its bin folder>)"
    fi
fi
[ -z "$missing" ] || { echo "gate.sh: missing:$missing"; fail; }

# One cargo job at a time in one build box (the gate and the pad's rebuild step).
lock=target/.build-lock
mkdir -p target
while ! mkdir "$lock" 2>/dev/null; do
    [ -s "$lock/pid" ] || sleep 1 # a new holder writes its pid just after mkdir
    holder=$(cat "$lock/pid" 2>/dev/null || true)
    if [ -z "$holder" ] || ! kill -0 "$holder" 2>/dev/null; then
        echo "gate.sh: taking over the build lock of dead pid ${holder:-unknown}"
        rm -rf "$lock"
    else
        echo "gate.sh: waiting for the build lock (pid ${holder:-unknown})"
        sleep 5
    fi
done
echo $$ >"$lock/pid"
trap 'rm -rf "$lock"' EXIT
fi
py311=${py311:-python3.11} # --list on a box without it still names the command

if want lint; then
    step cargo fmt --all --check
    step cargo clippy --locked --workspace --all-targets -- -D warnings
    # Intra-doc links resolve. The links below are broken in GUARDED src: fix one there and delete
    # its line here; a line that no longer matches fails as stale.
    doc_links_allowed='crates/goalcup-verify/src/history.rs: unresolved link to `A1`: no item named `A1` in scope
crates/goalcup/src/cli/log.rs: `line` is both a function and a macro: ambiguous link
crates/goalcup/src/upload/state.rs: `write` is both a function and a macro: ambiguous link
crates/goalcup/src/watchdog/mod.rs: `recover` is both a function and a module: ambiguous link'
    step sh -c 'found=$(RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links" cargo doc --locked --workspace --lib --no-deps --document-private-items --keep-going --message-format short 2>&1 | sed -n "s/^\(crates\/[^:]*\):[0-9]*:[0-9]*: error: /\1: /p" | LC_ALL=C sort -u); [ "$found" = "$1" ] || { printf "broken intra-doc links:\n%s\nallowed:\n%s\n" "$found" "$1"; exit 1; }' doc-links "$doc_links_allowed"
fi
if want rust; then
    if [ -n "$partition" ]; then
        step cargo nextest run --locked --workspace --partition "hash:$partition"
    else
        step cargo nextest run --locked --workspace
    fi
fi
if want rest; then
step cargo test --locked --workspace --doc # nextest does not run doctests
step npm --prefix server/worker test
# The real client against the real Worker under `wrangler dev`: the only tests where the two meet.
step cargo test --locked -p goalcup --test upload_worker -- --ignored
# fast skips the SQL scenarios only when PostgreSQL is absent and PG_BIN is not set; CI sets PG_BIN, so a
# missing initdb there fails check-sql.sh; full never skips.
if [ "$tier" = full ] || [ -n "${PG_BIN:-}" ] || have_initdb; then step sh server/worker/scripts/check-sql.sh; else [ -n "$list" ] || echo "gate.sh: SQL scenarios skipped (no initdb)"; fi
# A named list, not `discover -s scripts`: old script tests name the old crates. A new script test
# joins only if it guards one of the seven points, the format, masking or the never-stop rules (B10).
step python3 -m unittest scripts/test_install.py scripts/test_fetch_run.py scripts/test_gate.py
step "$py311" -m unittest discover -s scripts/pad -p 'test_*.py'
# The link checker needs Python 3.10 or later (`str | None` at import).
step "$py311" -m unittest scripts/test_check_links.py
step "$py311" scripts/check-links.py
# No personal path in tracked files: only the stand-in user names listed below are allowed. Each match
# alone (-o), so a stand-in cannot hide another path on its line; git grep's own error (above 1) fails.
step sh -c "p=\$(git grep -h -o -E '/(Users|home)/[A-Za-z0-9_.-]+'); s=\$?; [ \$s -le 1 ] || exit \$s; ! echo \"\$p\" | grep -v -E '^(/(Users|home)/(Shared|placeholder|user|p|you|h|u|x|runs|participant|secret-root|hermes|opencode|openclaw|claude|codex))?\$'"
fi

if [ "$tier" = full ]; then
    # Fails until the first #[ignore] test (e2e_run.rs or upload_worker.rs) merges in phase 2; phase 1
    # needs only fast. No --no-tests: nextest fails when none run, so a missing e2e_run.rs cannot pass.
    step cargo nextest run --locked --workspace --run-ignored only \
        -E 'not test(/^by_hand_/)'
    step cargo build --release --locked -p goalcup -p goalcup-verify
    if [ -z "$list" ]; then # the hook checks read built files; --list builds nothing
        hooks=$(grep -ac GOALCUP_TEST_ target/release/goalcup || true)
        echo "+ GOALCUP_TEST_ in target/release/goalcup: $hooks"
        [ "$hooks" = 0 ] || fail
        # The hooked debug build must hold the text, else the clean count above proves nothing.
        hooked=$(grep -ac GOALCUP_TEST_ target/debug/goalcup || true)
        echo "+ GOALCUP_TEST_ in target/debug/goalcup: $hooked"
        [ "${hooked:-0}" -gt 0 ] || { echo "gate.sh: target/debug/goalcup has no GOALCUP_TEST_ text, so the release grep proves nothing; waits on a hook reachable from main (PRD-06 calls Policy::from_env)"; fail; }
    fi
fi

[ -z "$list" ] || exit 0
echo "gate $tier: PASS in $(($(date +%s) - start))s"
