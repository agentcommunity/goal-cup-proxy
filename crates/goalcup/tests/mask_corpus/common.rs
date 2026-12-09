//! Support shared by the masking tests (PRD-05), included with `#[path]`: a seeded generator,
//! fake keys built from pieces, and one stream fed in pieces. Every key here is fake.

use goalcup::mask::{Masked, Masker};
use goalcup_format::StreamKind;
use std::ops::Range;

/// A small xorshift generator: deterministic, no dependency.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn chars(&mut self, set: &[u8], n: usize) -> String {
        (0..n).map(|_| set[self.below(set.len())] as char).collect()
    }
}

/// Every data row of `connectors/shapes.tsv` (seam S12) as its raw tab-separated fields, read
/// on its own the way the verifier reads it.
pub fn shape_rows() -> Vec<Vec<&'static str>> {
    include_str!("../../../../connectors/shapes.tsv")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
        .collect()
}

/// The kinds the shapes file marks as left-guarded.
pub fn guarded_kinds() -> Vec<String> {
    shape_rows()
        .into_iter()
        .filter(|row| row.get(1) == Some(&"1"))
        .map(|row| row[0].to_string())
        .collect()
}

pub const ALNUM: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
pub const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
pub const HEX: &[u8] = b"0123456789abcdef";
pub const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// `[A-Za-z0-9_\-]`, also the class of a shell value.
pub const B64URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `n` characters of `set`, deterministic, never a real key.
pub fn run(set: &[u8], n: usize, seed: usize) -> String {
    (0..n)
        .map(|i| set[(i * 7 + seed * 3 + 3) % set.len()] as char)
        .collect()
}

/// An armored PGP key block of `kind` (`PRIVATE` or `PUBLIC`): an armor header, a blank line,
/// twelve body lines of 64 base64 characters and a checksum line. Fake, built from [`run`].
pub fn pgp_block(kind: &str) -> String {
    let body: Vec<String> = (0..12).map(|i| run(B64, 64, 100 + i)).collect();
    format!(
        "-----BEGIN PGP {kind} KEY BLOCK-----\nComment: test\n\n{}\n=AbCd\n-----END PGP {kind} KEY BLOCK-----",
        body.join("\n")
    )
}

/// One fake key per guarded literal: its kind, the key, and the length of its fixed prefix.
pub fn keys() -> Vec<(&'static str, String, usize)> {
    let jwt = [
        "ey",
        "J",
        &run(ALNUM, 12, 6),
        ".",
        &run(ALNUM, 12, 7),
        ".",
        &run(ALNUM, 12, 8),
    ];
    vec![
        (
            "anthropic_key",
            ["sk-", "ant-", "api03-", &run(ALNUM, 30, 1)].concat(),
            3,
        ),
        (
            "openai_key",
            ["sk-", "proj-", &run(ALNUM, 30, 2)].concat(),
            3,
        ),
        (
            "github_token",
            ["github", "_pat_", &run(ALNUM, 30, 3)].concat(),
            11,
        ),
        ("github_token", ["gh", "p_", &run(ALNUM, 30, 4)].concat(), 4),
        (
            "aws_access_key",
            ["AK", "IA", &run(UPPER, 16, 5)].concat(),
            4,
        ),
        ("jwt", jwt.concat(), 3),
        ("slack_token", ["xo", "xb-", &run(ALNUM, 20, 9)].concat(), 5),
        ("google_key", ["AI", "za", &run(ALNUM, 35, 10)].concat(), 4),
        (
            "huggingface_token",
            ["h", "f_", &run(ALNUM, 30, 11)].concat(),
            3,
        ),
        ("npm_token", ["np", "m_", &run(ALNUM, 30, 12)].concat(), 4),
        ("xai_key", ["xa", "i-", &run(ALNUM, 30, 13)].concat(), 4),
        (
            "stripe_key",
            ["sk", "_live_", &run(ALNUM, 24, 14)].concat(),
            8,
        ),
        (
            "gitlab_token",
            ["gl", "pat-", &run(ALNUM, 24, 15)].concat(),
            6,
        ),
        (
            "digitalocean_token",
            ["do", "p_v1_", &run(HEX, 40, 16)].concat(),
            7,
        ),
        (
            "aws_access_key",
            ["AS", "IA", &run(UPPER, 16, 17)].concat(),
            4,
        ),
    ]
}

/// A fake Google authentication key: `AQ.` and 50 more.
pub fn aq_key(seed: usize) -> String {
    ["A", "Q.", &run(B64URL, 50, seed)].concat()
}

/// One fake key per provider and gateway literal, `sk-` providers included: the kind that
/// masks it, the key, and the length of its fixed prefix.
pub fn provider_keys() -> Vec<(&'static str, String, usize)> {
    let k = |kind, parts: &[&str], prefix| (kind, parts.concat(), prefix);
    vec![
        k("openai_key", &["s", "k-", &run(ALNUM, 32, 60)], 3), // DeepSeek
        k("openai_key", &["s", "k-", &run(ALNUM, 48, 61)], 3), // Moonshot / Kimi
        k("openai_key", &["s", "k-", &run(HEX, 32, 62)], 3),   // DashScope
        k("openai_key", &["s", "k-or-", "v1-", &run(HEX, 64, 63)], 3), // OpenRouter
        ("google_auth_key", aq_key(34), 3),
        k("groq_key", &["gs", "k_", &run(ALNUM, 52, 64)], 4),
        k("cerebras_key", &["cs", "k-", &run(ALNUM, 48, 65)], 4),
        k("cerebras_key", &["cs", "k_", &run(ALNUM, 48, 66)], 4),
        k("fireworks_key", &["f", "w_", &run(ALNUM, 24, 67)], 3),
        k("vercel_gateway_key", &["vc", "k_", &run(ALNUM, 56, 68)], 4),
        k("together_key", &["tgp", "_v1_", &run(B64URL, 43, 69)], 7),
        k("sgamp_key", &["sga", "mp_user_", &run(B64URL, 40, 70)], 6),
        k("fk_key", &["f", "k-", &run(ALNUM, 40, 71)], 3),
        k(
            "bedrock_key",
            &["AB", "SK", BEDROCK_LONG, &run(B64, 102, 72)],
            22,
        ),
        k(
            "bedrock_key",
            &["bedrock-", "api-key-", BEDROCK_SHORT, &run(B64, 172, 73)],
            44,
        ),
        k(
            "supabase_key",
            &[
                "sb_",
                "secret_",
                &run(B64URL, 22, 74),
                "_",
                &run(ALNUM, 8, 75),
            ],
            10,
        ),
        k("supabase_key", &["sb", "p_", &run(HEX, 40, 76)], 4),
        k(
            "cloudflare_token",
            &["cf", "k_", &run(ALNUM, 40, 77), &run(HEX, 8, 78)],
            4,
        ),
        k(
            "cloudflare_token",
            &["cf", "ut_", &run(ALNUM, 40, 79), &run(HEX, 8, 80)],
            5,
        ),
        k(
            "cloudflare_token",
            &["cf", "at_", &run(ALNUM, 40, 81), &run(HEX, 8, 82)],
            5,
        ),
        k(
            "cloudflare_token",
            &["cf", "ast_", &run(ALNUM, 40, 85), &run(HEX, 8, 86)],
            6,
        ),
        k("nvidia_key", &["nv", "api-", &run(B64URL, 64, 87)], 6),
        k(
            "slack_token",
            &[
                "xa",
                "pp-",
                "1-A",
                &run(UPPER, 10, 88),
                "-",
                &run(HEX, 13, 89),
                "-",
                &run(HEX, 64, 90),
            ],
            5,
        ),
        k("slack_token", &["xo", "xe-", "1-", &run(ALNUM, 146, 91)], 5),
    ]
}

/// The fixed start of a Bedrock key's base64 body: of `BedrockAPIKey-` (long-term) and of
/// `bedrock.amazonaws.com` (short-term).
const BEDROCK_LONG: &str = "QmVkcm9ja0FQSUtleS";
const BEDROCK_SHORT: &str = "YmVkcm9jay5hbWF6b25hd3MuY29t";

/// The first fake key of `kind`, from [`keys`] then [`provider_keys`], and the `n`th one.
pub fn key_of(kind: &str, n: usize) -> String {
    keys()
        .into_iter()
        .chain(provider_keys())
        .filter(|k| k.0 == kind)
        .nth(n)
        .map(|k| k.1)
        .expect("a fake key of that kind")
}

/// One stream of `kind` fed `input` cut at `cuts`, ended by `finish`, spans made absolute.
pub fn stream_in(m: &Masker, kind: StreamKind, input: &[u8], cuts: &[usize]) -> Masked {
    let mut s = m.stream(kind);
    let mut all = Masked::default();
    let mut at = 0;
    for &cut in cuts.iter().chain([input.len()].iter()) {
        let cut = cut.clamp(at, input.len());
        append(&mut all, s.push(&input[at..cut]));
        at = cut;
    }
    append(&mut all, s.finish());
    all
}

/// `piece` after `all`, its spans made relative to `all`.
pub fn append(all: &mut Masked, piece: Masked) {
    let base = all.bytes.len();
    all.bytes.extend(piece.bytes);
    all.spans.extend(piece.spans.into_iter().map(|mut s| {
        s.start += base;
        s
    }));
}

pub fn random_cuts(rng: &mut Rng, len: usize, max: usize) -> Vec<usize> {
    let mut cuts = Vec::new();
    let mut at = 0;
    while at < len {
        at += 1 + rng.below(max);
        cuts.push(at.min(len));
    }
    cuts
}

/// The length is kept, every span is non-empty and inside the bytes, bytes inside spans are
/// `*` and bytes outside are the input's.
pub fn only_spans_changed(input: &[u8], out: &Masked) -> bool {
    let mut set = vec![false; input.len()];
    for s in &out.spans {
        if s.len == 0 || s.start + s.len > input.len() {
            return false;
        }
        set[s.start..s.start + s.len].fill(true);
    }
    out.bytes.len() == input.len()
        && (0..input.len()).all(|i| out.bytes[i] == if set[i] { b'*' } else { input[i] })
}

/// Every byte of `r` in `out` is `*`.
pub fn starred(out: &Masked, r: Range<usize>) -> bool {
    out.bytes
        .get(r)
        .is_some_and(|b| b.iter().all(|&b| b == b'*'))
}
