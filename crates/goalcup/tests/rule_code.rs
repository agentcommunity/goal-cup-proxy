//! Point 7 and the AGENTS.md hard rule: no harness names in core code. A harness and a model host
//! are data (`connectors/`), so no string literal in `crates/goalcup/src` or
//! `crates/goalcup-format/src` holds a connector id (the stem of each flat `connectors/*.toml`), a
//! connector's `program` (`codex`, `claude`, ...) or a host from `connectors/model-hosts.toml` outside its `expected` array, all
//! matched case-insensitively as whole tokens. The lists are read at test time, so a new connector
//! or host is covered with no edit here. Comments and identifiers are not scanned.
//!
//! It also includes the shared support code, so the gate compiles and lints `tests/common` on every
//! merge even before another test binary uses it.

#[allow(unused)]
mod common;

use std::ops::Range;
use std::path::{Path, PathBuf};

/// Exceptions: (file from the repository root, literal text, reason). An empty text exempts the
/// whole file. An entry that no longer excuses a hit fails as stale.
const ALLOWED: &[(&str, &str, &str)] = &[];

/// Connector ids and programs, then the fixed dotted parts of each host pattern
/// (`*.maas.aliyuncs.com` gives `maas.aliyuncs.com`, `bedrock-runtime.*.amazonaws.com` gives
/// `amazonaws.com`).
fn banned(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root.join("connectors")).expect("connectors/") {
        let path = entry.expect("entry").path();
        let stem = path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        if path.extension().is_some_and(|e| e == "toml")
            && !["model-hosts", "tiers"].contains(&&*stem)
        {
            let text = std::fs::read_to_string(&path).expect("connector file");
            let program = program(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            out.extend([stem, program.to_ascii_lowercase()]);
        }
    }
    let hosts = std::fs::read_to_string(root.join("connectors/model-hosts.toml")).expect("hosts");
    // Expected hosts (GitHub, registries) are not harness or model names, and core links github.com.
    for line in hosts
        .lines()
        .take_while(|l| !l.starts_with("expected"))
        .map(|l| l.split('#').next().unwrap())
    {
        for pattern in line.split('"').skip(1).step_by(2) {
            let labels: Vec<_> = pattern.split('.').collect();
            for fixed in labels
                .split(|label| label.contains('*'))
                .filter(|run| run.len() > 1)
            {
                out.push(fixed.join(".").to_ascii_lowercase());
            }
        }
    }
    assert!(
        out.len() > 8,
        "too few names read from connectors/: {out:?}"
    );
    out
}

/// A connector file's `program`, read as TOML; else the parse error, or that there is none.
fn program(text: &str) -> Result<String, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
    let program = table.get("program").and_then(toml::Value::as_str);
    program
        .map(str::to_owned)
        .ok_or_else(|| "no program".into())
}

/// A valid TOML comment after `program` does not hide the name from the guard.
#[test]
fn a_program_line_with_a_trailing_comment_still_names_the_program() {
    let text = "id = \"a-cli\"\nname = \"A\"\nprogram = \"agent\" # the binary on PATH\n";
    assert_eq!(program(text).as_deref(), Ok("agent"));
}

/// Whether `lower` holds `name` with no `[a-z0-9]` right before or after it.
fn names_token(lower: &str, name: &str) -> bool {
    let token = |c: Option<u8>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    lower.match_indices(name).any(|(at, _)| {
        !token(lower[..at].bytes().next_back()) && !token(lower[at + name.len()..].bytes().next())
    })
}

/// Every string literal (plain, byte, raw) with its first line; comments and char literals skipped.
fn string_literals(source: &str) -> Vec<(usize, String)> {
    lex(source)
        .into_iter()
        .filter(|(_, _, string)| *string)
        .map(|(line, text, _)| (line, source[text].to_string()))
        .collect()
}

/// The source with every comment, char literal and string literal's text blanked to spaces (line
/// breaks kept), so a scan reads only code.
fn code(source: &str) -> String {
    let mut b = source.as_bytes().to_vec();
    for (_, range, _) in lex(source) {
        b[range]
            .iter_mut()
            .filter(|c| **c != b'\n')
            .for_each(|c| *c = b' ');
    }
    String::from_utf8(b).unwrap()
}

/// What is not code: (first line, byte range, whether it is a string literal's text) for every
/// comment, char literal and string literal (plain, byte, raw).
fn lex(source: &str) -> Vec<(usize, Range<usize>, bool)> {
    let b = source.as_bytes();
    let (mut out, mut line, mut i) = (Vec::new(), 1, 0);
    while i < b.len() {
        if b[i..].starts_with(b"//") {
            let len = b[i..]
                .iter()
                .position(|c| *c == b'\n')
                .unwrap_or(b.len() - i);
            out.push((line, i..i + len, false));
            i += len;
            continue;
        }
        if b[i..].starts_with(b"/*") {
            let (start, first) = (i, line);
            let mut depth = 0;
            while i < b.len() {
                if b[i..].starts_with(b"/*") || b[i..].starts_with(b"*/") {
                    depth += if b[i] == b'/' { 1 } else { -1 };
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    line += usize::from(b[i] == b'\n');
                    i += 1;
                }
            }
            out.push((first, start..i, false));
            continue;
        }
        match b[i] {
            b'\n' => line += 1,
            // A char literal ('"', '\'', '\u{22}'); a lifetime has no closing quote.
            b'\'' => {
                // The escaped character itself may be a quote ('\''), so the close is after it.
                let end = if b.get(i + 1) == Some(&b'\\') {
                    b.get(i + 3..)
                        .and_then(|rest| rest.iter().position(|c| *c == b'\''))
                        .map(|p| i + 3 + p)
                } else {
                    let len = source[i + 1..].chars().next().map_or(1, char::len_utf8);
                    (b.get(i + 1 + len) == Some(&b'\'')).then_some(i + 1 + len)
                };
                if let Some(end) = end {
                    out.push((line, i..end + 1, false));
                    i = end + 1;
                    continue;
                }
            }
            b'"' => {
                let hashes = b[..i].iter().rev().take_while(|c| **c == b'#').count();
                let at = i - hashes;
                let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
                let raw = at > 0
                    && b[at - 1] == b'r'
                    && (at < 2 || !ident(b[at - 2]) || b[at - 2] == b'b');
                let mut j = i + 1;
                while j < b.len() {
                    if raw
                        && b[j] == b'"'
                        && b[j + 1..].iter().take_while(|c| **c == b'#').count() >= hashes
                    {
                        break;
                    } else if !raw && b[j] == b'\\' {
                        j += 1;
                    } else if !raw && b[j] == b'"' {
                        break;
                    }
                    j += 1;
                }
                let text = i + 1..j.min(b.len());
                let lines = source[text.clone()].matches('\n').count();
                out.push((line, text, true));
                line += lines;
                i = j + 1 + if raw { hashes } else { 0 };
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn rust_files_below(path: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())) {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            rust_files_below(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn one_system_no_harness_or_host_names_in_core() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let names = banned(&root);
    let mut files = Vec::new();
    for dir in ["crates/goalcup/src", "crates/goalcup-format/src"] {
        rust_files_below(&root.join(dir), &mut files);
    }
    files.sort();
    let (mut hits, mut used) = (Vec::new(), vec![false; ALLOWED.len()]);
    for path in &files {
        let file = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{file}: {e}"));
        for (line, literal) in string_literals(&source) {
            let lower = literal.to_ascii_lowercase();
            if !names.iter().any(|name| names_token(&lower, name)) {
                continue;
            }
            match ALLOWED
                .iter()
                .position(|(f, text, _)| *f == file && literal.contains(text))
            {
                Some(n) => used[n] = true,
                None => hits.push(format!("{file}:{line}: {literal:?}")),
            }
        }
    }
    assert!(
        hits.is_empty(),
        "harness and host names are connector data, not core code:\n{}",
        hits.join("\n")
    );
    let stale: Vec<_> = ALLOWED
        .iter()
        .zip(&used)
        // A whole-file entry whose file is absent waits for its file.
        .filter(|((file, text, _), used)| !**used && (!text.is_empty() || root.join(file).exists()))
        .map(|((file, text, _), _)| format!("{file}: {text:?}"))
        .collect();
    assert!(
        stale.is_empty(),
        "ALLOWED entries that excuse nothing any more:\n{}",
        stale.join("\n")
    );
}

/// Each `src` file of the three crates, from the repository root, with its code (see [`code`]).
fn src_code(root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for dir in [
        "crates/goalcup/src",
        "crates/goalcup-format/src",
        "crates/goalcup-verify/src",
    ] {
        rust_files_below(&root.join(dir), &mut files);
    }
    files.sort();
    files
        .iter()
        .map(|path| {
            let file = path.strip_prefix(root).unwrap().to_string_lossy();
            let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{file}: {e}"));
            (file.replace('\\', "/"), code(&source))
        })
        .collect()
}

fn line_of(code: &str, at: usize) -> usize {
    code[..at].matches('\n').count() + 1
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The index of the bracket that closes the one at `open`.
fn closing(code: &str, open: usize) -> usize {
    let mut depth = 0;
    for (i, c) in code[open..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            return open + i;
        }
    }
    code.len()
}

/// `text` split at each `sep` outside brackets (and outside `<>` when `angles`).
fn split_top(text: &str, sep: char, angles: bool) -> Vec<&str> {
    let (mut out, mut depth, mut from, mut last) = (Vec::new(), 0, 0, ' ');
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            '<' if angles => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '>' if angles && last != '-' => depth -= 1,
            c if c == sep && depth == 0 => {
                out.push(&text[from..i]);
                from = i + c.len_utf8();
            }
            _ => {}
        }
        last = c;
    }
    out.push(&text[from..]);
    out
}

/// Every `struct` or `enum` (per `keyword`) with braces: (offset, name, whether `pub`, the text
/// from the item before it (its attributes), its body).
fn items<'a>(code: &'a str, keyword: &str) -> Vec<(usize, &'a str, bool, &'a str, &'a str)> {
    let mut out = Vec::new();
    for (at, _) in code.match_indices(keyword) {
        if code[..at].ends_with(is_ident) || !code[at + keyword.len()..].starts_with(' ') {
            continue;
        }
        let rest = code[at + keyword.len()..].trim_start();
        let name = &rest[..rest.find(|c| !is_ident(c)).unwrap_or(rest.len())];
        let Some(open) = code[at..].find(['{', ';', '(']).map(|i| at + i) else {
            continue;
        };
        if !code[open..].starts_with('{') {
            continue;
        }
        let before = code[..at].rfind(['}', ';', '{']).map_or(0, |i| i + 1);
        let public = code[..at].trim_end().ends_with("pub");
        let body = &code[open + 1..closing(code, open)];
        out.push((at, name, public, &code[before..at], body));
    }
    out
}

/// The named fields in a struct body (or a struct-like enum variant's): (whether `pub`, name,
/// type), attributes dropped.
fn fields(body: &str) -> Vec<(bool, &str, &str)> {
    let mut out = Vec::new();
    for mut field in split_top(body, ',', true) {
        field = field.trim();
        while field.starts_with("#[") {
            field = field[closing(field, 1) + 1..].trim_start();
        }
        let public = field.starts_with("pub ");
        if public {
            field = field[4..].trim_start();
        } else if field.starts_with("pub(") {
            field = field[closing(field, 3) + 1..].trim_start();
        }
        let Some((name, ty)) = field.split_once(':') else {
            continue;
        };
        if !ty.starts_with(':') && !name.trim().is_empty() && name.trim().chars().all(is_ident) {
            out.push((public, name.trim(), ty.trim()));
        }
    }
    out
}

/// Fails on each hit (file, key, where) no `allowed` entry (file, key, reason) excuses, then on
/// each entry that excuses nothing any more.
fn check(rule: &str, hits: Vec<(String, String, String)>, allowed: &[(&str, &str, &str)]) {
    let mut used = vec![false; allowed.len()];
    let mut left = Vec::new();
    for (file, key, at) in hits {
        match allowed.iter().position(|(f, k, _)| *f == file && *k == key) {
            Some(n) => used[n] = true,
            None => left.push(at),
        }
    }
    assert!(left.is_empty(), "{rule}:\n{}", left.join("\n"));
    let stale: Vec<_> = allowed
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|((file, key, _), _)| format!("{file}: {key}"))
        .collect();
    assert!(
        stale.is_empty(),
        "allowed entries that excuse nothing any more:\n{}",
        stale.join("\n")
    );
}

/// A `matches!` that names three or more variants of one enum is a set the compiler cannot check:
/// a new variant lands on the `false` side with no error (CR5-4, `yields_calls`). Write a `match`
/// that names every variant. (file, first alternative, reason); a stale entry fails.
const SETS_ALLOWED: &[(&str, &str, &str)] = &[
    (
        "crates/goalcup/src/cli/status.rs",
        "State::Recover { .. }",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup/src/cli/text.rs",
        "Upload::Sending",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup/src/cli/upload.rs",
        "Outcome::Done",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup/src/cli/upload.rs",
        "Outcome::StillRecording",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup/src/mask/stream.rs",
        "MaskWalk::Dots(3)",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup/src/pipeline/handle.rs",
        "StreamKind::Conn",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup/src/pipeline/mask_worker.rs",
        "StreamKind::Conn",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup/src/pipeline/seal.rs",
        "SealReason::Deadline",
        "GUARDED: next src PR",
    ),
    (
        "crates/goalcup-verify/src/honesty.rs",
        "MemoryGuard",
        "GUARDED: next src PR",
    ),
];

#[test]
fn a_set_of_three_or_more_variants_is_an_exhaustive_match() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let variant = |alt: &&str| {
        let alt = alt.trim().trim_start_matches('&').trim_start();
        let name = &alt[..alt.find(|c| !is_ident(c)).unwrap_or(alt.len())];
        name.starts_with(|c: char| c.is_ascii_uppercase())
            && name.contains(|c: char| c.is_ascii_lowercase())
            && !["Some", "None", "Ok", "Err"].contains(&name)
    };
    let mut hits = Vec::new();
    for (file, code) in src_code(&root) {
        for (at, _) in code.match_indices("matches!(") {
            let open = at + "matches!".len();
            let body = &code[open + 1..closing(&code, open)];
            let Some(comma) = split_top(body, ',', false).first().map(|s| s.len()) else {
                continue;
            };
            let pattern = body[(comma + 1).min(body.len())..]
                .trim()
                .trim_end_matches(',');
            let pattern = pattern.split(" if ").next().unwrap();
            let alts: Vec<_> = split_top(pattern, '|', false)
                .into_iter()
                .filter(variant)
                .collect();
            if alts.len() >= 3 {
                let first = alts[0].trim().to_string();
                let at = format!("{file}:{}: {first}", line_of(&code, at));
                hits.push((file.clone(), first, at));
            }
        }
    }
    check(
        "a set of three or more variants is a match",
        hits,
        SETS_ALLOWED,
    );
}

/// Every `pub` field of a non-serde `pub struct` in `src` is read somewhere in `src`: rustc's
/// dead_code cannot see it, because the modules are `pub` for the tests (R15-3, `took_ms`).
/// (file, field, reason); a stale entry fails.
const FIELDS_ALLOWED: &[(&str, &str, &str)] = &[(
    "crates/goalcup/src/native/mod.rs",
    "took_ms",
    "GUARDED: R15-3 deletes it",
)];

#[test]
fn no_pub_field_is_only_written() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = src_code(&root);
    let all: String = files.iter().map(|(_, code)| code.as_str()).collect();
    // `.name`, or the shorthand `name,` / `name }`; a same-named field elsewhere hides a hit.
    let read = |name: &str| {
        all.match_indices(name).any(|(at, _)| {
            let after = &all[at + name.len()..];
            !after.starts_with(is_ident)
                && (all[..at].ends_with('.')
                    || !all[..at].ends_with(is_ident) && after.trim_start().starts_with([',', '}']))
        })
    };
    let mut hits = Vec::new();
    for (file, code) in &files {
        for (at, name, public, attributes, body) in items(code, "struct") {
            if !public || attributes.contains("Serialize") || attributes.contains("Deserialize") {
                continue;
            }
            for (_, field, _) in fields(body).into_iter().filter(|f| f.0) {
                if !read(field) {
                    let at = format!("{file}:{}: {name}::{field}", line_of(code, at));
                    hits.push((file.clone(), field.to_string(), at));
                }
            }
        }
    }
    check("a pub field nothing reads", hits, FIELDS_ALLOWED);
}

/// Point 4: a struct or enum field whose name holds a secret word (secret, token, password,
/// credential as a whole `_`-separated word, or api_key, private_key) has a type with its own redacting Debug (like
/// `upload::client::Token`), never `String`, `Vec<u8>` or `&str`, so `{:?}`, a panic message or
/// serde cannot print it. `tokens` is a count and `secret_files` are paths. (file, field, reason);
/// a stale entry fails.
const SECRETS_ALLOWED: &[(&str, &str, &str)] = &[(
    "crates/goalcup/src/cli/approve.rs",
    "credential",
    "GUARDED: Polled has no Debug or Serialize; wrap it in the next src PR",
)];

#[test]
fn a_secret_field_is_never_a_plain_string() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let secret = |name: &str| {
        let name = name.to_ascii_lowercase();
        name != "secret_files"
            && (name
                .split('_')
                .any(|w| ["secret", "token", "password", "credential"].contains(&w))
                || ["api_key", "private_key"].iter().any(|w| name.contains(w)))
    };
    let plain = |ty: &str| {
        let ty: String = ty.split_whitespace().collect();
        let ty = ty
            .strip_prefix("Option<")
            .and_then(|t| t.strip_suffix('>'))
            .unwrap_or(&ty);
        ty == "String" || ty == "Vec<u8>" || ty.starts_with('&') && ty.ends_with("str")
    };
    let mut hits = Vec::new();
    for (file, code) in src_code(&root) {
        let mut bodies: Vec<_> = items(&code, "struct")
            .into_iter()
            .map(|(at, name, _, _, body)| (at, name, body))
            .collect();
        for (at, name, _, _, body) in items(&code, "enum") {
            for variant in split_top(body, ',', true) {
                if let Some(open) = variant.find('{') {
                    bodies.push((at, name, &variant[open + 1..closing(variant, open)]));
                }
            }
        }
        for (at, name, body) in bodies {
            for (_, field, ty) in fields(body) {
                if secret(field) && plain(ty) {
                    let at = format!("{file}:{}: {name}::{field}: {ty}", line_of(&code, at));
                    hits.push((file.clone(), field.to_string(), at));
                }
            }
        }
    }
    check("a secret field is a plain string", hits, SECRETS_ALLOWED);
}
