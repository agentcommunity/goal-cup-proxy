//! The shared secret shapes (seam S12, PRD-05 section 2) and the rules they make.
//!
//! This part reads `connectors/shapes.tsv` on its own, through `include_str!`, the way the
//! verifier does, so it pins the data file without any `mask::` API.

#[allow(dead_code)]
#[path = "mask_corpus/common.rs"]
mod common;

use common::{
    ALNUM, B64, B64URL, Rng, aq_key, key_of, keys, only_spans_changed, provider_keys, run,
    shape_rows, starred,
};

/// The literal kinds in `shapes.tsv` order. The JSON literal (10) and the shell literal (11)
/// are fixed indexes the stream relies on; `url_password` (12) took the slot `email` left. The
/// pad's C3 reads these names and this order (PRD-05 amendments).
const KINDS: &[&str] = &[
    "anthropic_key",
    "openai_key",
    "masked_key",
    "github_token",
    "github_token",
    "aws_access_key",
    "bearer",
    "jwt",
    "private_key",
    "slack_token",
    "generic_secret_assignment",
    "generic_secret_assignment",
    "url_password",
    "google_key",
    "huggingface_token",
    "npm_token",
    "xai_key",
    "stripe_key",
    "gitlab_token",
    "digitalocean_token",
    "google_auth_key",
    "groq_key",
    "cerebras_key",
    "fireworks_key",
    "vercel_gateway_key",
    "together_key",
    "sgamp_key",
    "fk_key",
    "bedrock_key",
    "bedrock_key",
    "stripe_webhook_secret",
    "run_credential",
    "supabase_key",
    "supabase_key",
    "cloudflare_token",
    "cloudflare_token",
    "cloudflare_token",
    "nvidia_key",
];

#[test]
fn shapes_tsv_is_the_shared_list() {
    let rows = shape_rows();
    assert!(
        rows.iter().all(|r| r.len() == 3),
        "a row is kind, guard, regex"
    );
    let kinds: Vec<&str> = rows.iter().map(|r| r[0]).collect();
    assert_eq!(kinds, KINDS);
}

// ── the masker over whole inputs (PRD-05 sections 2 to 5) ─────────────────────────────────

use goalcup::connector::{self, FieldValue, MaskPattern, MaskRule};
use goalcup::mask::{FAIL_CLOSED, Masked, Masker};

type Res = Result<(), Box<dyn std::error::Error>>;

fn masker() -> Result<Masker, goalcup::mask::MaskError> {
    Masker::new(&[], Vec::new())
}

/// The kind name of each span of `out`.
fn kinds(m: &Masker, out: &Masked) -> Vec<String> {
    let rules = m.mask_rules();
    out.spans
        .iter()
        .map(|s| rules.get(s.rule).cloned().unwrap_or_default())
        .collect()
}

fn assert_masks(m: &Masker, input: &str, secret: &str) {
    let out = m.mask_whole(input.as_bytes());
    assert!(only_spans_changed(input.as_bytes(), &out));
    let at = input.find(secret).unwrap_or(usize::MAX);
    assert!(
        at != usize::MAX && starred(&out, at..at + secret.len()),
        "{input:?} not masked"
    );
}

fn assert_clear(m: &Masker, input: &str) {
    let out = m.mask_whole(input.as_bytes());
    assert_eq!(out.bytes, input.as_bytes(), "{input:?} changed");
    assert!(out.spans.is_empty(), "{input:?}: {:?}", kinds(m, &out));
}

#[test]
fn mask_rules_lists_kinds_then_connectors_then_run_secret_then_fail_closed() -> Res {
    let mut want: Vec<String> = Vec::new();
    for &kind in KINDS {
        if !want.iter().any(|k| k == kind) {
            want.push(kind.to_string());
        }
    }
    let plain: Vec<String> = [want.clone(), vec!["run_secret".into(), FAIL_CLOSED.into()]].concat();
    assert_eq!(masker()?.mask_rules(), plain);

    let codex = connector::load("codex-cli", None)?.mask;
    let mut rules = codex.clone();
    rules.push(codex[0].clone());
    let m = Masker::new(&rules, Vec::new())?;
    let mut with: Vec<String> = want.clone();
    for r in &codex {
        if !with.contains(&r.kind) {
            with.push(r.kind.clone());
        }
    }
    with.extend(["run_secret".to_string(), FAIL_CLOSED.to_string()]);
    assert_eq!(m.mask_rules(), with);
    assert_eq!(m.mask_rules().last().map(String::as_str), Some(FAIL_CLOSED));
    Ok(())
}

#[test]
fn url_password_cases() -> Res {
    let m = masker()?;
    let pass = ["hun", "ter2"].concat();
    let out = m.mask_whole(format!("postgres://app:{pass}@localhost:5432").as_bytes());
    assert_eq!(out.bytes, b"postgres://app:*******@localhost:5432");
    assert_eq!(kinds(&m, &out), ["url_password"]);
    assert_masks(&m, &format!(r#"{{"u":"https:\/\/u:{pass}@h"}}"#), &pass);
    assert_masks(
        &m,
        &format!("git remote -v\norigin\thttps://bob:{pass}@git.example.test/r"),
        &pass,
    );
    for left_alone in [
        "ssh://git@github.com",
        "https://host:443/path",
        "npm:react@18",
        "mail alice@example.com",
    ] {
        assert_clear(&m, left_alone);
    }
    // Over-masked, accepted (section 5).
    let out = m.mask_whole(b"//127.0.0.1:8080@x");
    assert_eq!(out.bytes, b"//127.0.0.1:****@x");
    let out = m.mask_whole(b"// a note //a:b@c");
    assert_eq!(out.bytes, b"// a note //a:*@c");
    Ok(())
}

/// K12: a URL credential of 81 or 190 characters stays masked (`url_password` took over from
/// the dropped `email` rule).
#[test]
fn long_url_credentials_stay_masked() -> Res {
    let m = masker()?;
    let t81 = run(ALNUM, 81, 20);
    let t190 = run(ALNUM, 190, 21);
    assert_masks(
        &m,
        &format!("curl https://user:{t81}@artifacts.example.com/x\n"),
        &t81,
    );
    assert_masks(
        &m,
        &format!("origin\thttps://x-token-auth:{t190}@bitbucket.org/team/repo.git (fetch)\n"),
        &t190,
    );
    Ok(())
}

/// Section 4: each allowed left context masks a guarded key, each glue byte does not.
#[test]
fn the_left_guard_keeps_escapes_and_drops_glue() -> Res {
    let m = masker()?;
    let contexts = [
        "",
        "\n",
        "\\n",
        "\\\\n",
        "\\\\\\\\n",
        "\t",
        "\\t",
        "\\u0041",
        "\\x41",
        "%3D",
        "%20",
        "\x1b[32m",
        "\\u001b[32m",
        "\\\\u001b[1;32m",
        "\\x1b[0m",
        "-",
        "token-",
        " ",
        "=",
        "\"",
    ];
    for (kind, key, _) in keys() {
        for ctx in contexts {
            let input = format!("{ctx}{key} end");
            let out = m.mask_whole(input.as_bytes());
            assert!(only_spans_changed(input.as_bytes(), &out));
            assert!(
                starred(&out, ctx.len()..ctx.len() + key.len()),
                "{kind} after {ctx:?} not masked"
            );
        }
        for glue in ["x", "Z", "7", "_", "KEY_", "\\\\"] {
            let input = format!("{glue}{key} end");
            let out = m.mask_whole(input.as_bytes());
            let raw = &out.bytes[glue.len()..glue.len() + key.len()];
            if glue == "\\\\" {
                // Two backslashes are an escaped backslash, not glue.
                assert!(raw.iter().all(|&b| b == b'*'), "{kind} after {glue:?}");
            } else {
                assert_eq!(raw, key.as_bytes(), "{kind} after {glue:?} was masked");
            }
        }
    }
    Ok(())
}

/// A long base64url run (Codex's `encrypted_content`) with key prefixes inside, none right
/// after a `-`, comes through byte for byte, whole and streamed, and the stream never holds
/// it. A `-sk-` inside shows the hit the default class `[A-Za-z0-9_]` lets through (PRD-00 owner
/// question 10).
#[test]
fn a_base64url_blob_with_key_prefixes_inside_is_left_alone() -> Res {
    let m = masker()?;
    let mut blob = String::new();
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_";
    let mut rng = Rng(0x5EED);
    let planted = ["sk-", "hf_", "ghp_", "AIza", "eyJ"];
    while blob.len() < 20 * 1024 {
        let x = rng.next();
        match x % 97 {
            0 => blob.push_str("-9"),
            1 => blob.push_str(planted[(x / 97 % 5) as usize]),
            _ => blob.push(alphabet[(x / 97 % 63) as usize] as char),
        }
    }
    let input = format!(r#"{{"type":"reasoning","encrypted_content":"Q{blob}"}}"#);
    assert_clear(&m, &input);
    let mut s = m.stream(goalcup_format::StreamKind::WsUp);
    let (mut pushed, mut back) = (0usize, 0usize);
    let mut all = Vec::new();
    for piece in input.as_bytes().chunks(1000) {
        pushed += piece.len();
        let out = s.push(piece);
        back += out.bytes.len();
        assert!(out.spans.is_empty());
        all.extend(out.bytes);
        assert!(pushed - back <= 2100, "{} bytes held", pushed - back);
    }
    let out = s.boundary();
    assert!(out.spans.is_empty());
    all.extend(out.bytes);
    assert_eq!(all, input.as_bytes());

    let key = ["sk-", &run(ALNUM, 30, 30)].concat();
    let input = format!(r#"{{"encrypted_content":"Qab-{key}-rest_of_blob"}}"#);
    let out = m.mask_whole(input.as_bytes());
    assert_eq!(kinds(&m, &out), ["openai_key"]);
    let at = input.find(&key).unwrap_or(0);
    assert!(starred(&out, at..at + key.len()));
    Ok(())
}

/// K2: form-encoded refresh tokens are masked; a path after `--token=` is not.
#[test]
fn form_encoded_refresh_tokens_are_masked() -> Res {
    let m = masker()?;
    assert_masks(
        &m,
        r#"{"refresh_token":"1\/\/0gAbCdEfGhIjKlMnOpQrStUv"}"#,
        "0gAbCdEfGhIjKlMnOpQrStUv",
    );
    assert_masks(
        &m,
        "grant_type=refresh_token&refresh_token=1%2F%2F0gAbCdEfGhIjKlMnOpQrStUv",
        "0gAbCdEfGhIjKlMnOpQrStUv",
    );
    assert_masks(
        &m,
        "grant_type=refresh_token&refresh_token=0.AXoA-bcdefghijklmnopqrstuvwxyz_0123",
        "AXoA-bcdefghijklmnopqrstuvwxyz_0123",
    );
    for probe in [
        "git clone --token=src/components/some-long-file-name.tsx",
        "let token = entry.keys.signing_key",
        "token=0123456789abcd%2F",
    ] {
        assert_clear(&m, probe);
    }
    Ok(())
}

/// K7: a provider key echoed masked is masked again, as `masked_key`.
#[test]
fn masked_key_forms_are_masked() -> Res {
    let m = masker()?;
    let stars = "*".repeat(39);
    for (text, mask) in [
        (
            "Incorrect API key provided: sk-abcde...wxyz.",
            "sk-abcde...wxyz",
        ),
        ("key sk-0...cdef here", "sk-0...cdef"),
        ("'sk-ab\u{2026}wxyz'", "sk-ab\u{2026}wxyz"),
        (r#""sk-ab…wxyz""#, r"sk-ab…wxyz"),
        (
            &format!("sk-R7aMV{stars}oKYo"),
            &format!("sk-R7aMV{stars}oKYo"),
        ),
    ] {
        let out = m.mask_whole(text.as_bytes());
        assert!(only_spans_changed(text.as_bytes(), &out));
        assert_eq!(kinds(&m, &out), ["masked_key"], "{text}");
        let at = text.find(mask).unwrap_or(0);
        assert!(starred(&out, at..at + mask.len()), "{text}");
    }
    Ok(())
}

/// Section 3: no rule span holds an unescaped quote or splits an escape, and a span over part
/// of a character covers the character.
#[test]
fn no_rule_span_holds_a_quote_or_splits_an_escape() -> Res {
    let m = masker()?;
    let key = ["gh", "p_", &run(ALNUM, 30, 40)].concat();
    let value = run(ALNUM, 24, 41);
    let inputs = [
        format!("password: \"{value}\""),
        format!("password: \\\"{value}\\\""),
        format!("{{\\\"api_key\\\": \\\"{value}\\\"}}"),
        format!("{{\"text\":\"line\\n{key}\\nnext\"}}"),
        format!("{{\"text\":\"\\\\\\n{key}\\\"\"}}"),
        format!("token = '{value}'"),
        format!("Bearer {value}\\\"x"),
        format!("{{\"k\":\"\u{e9}{key}\u{e9}\"}}"),
        format!(
            "{{\"c\":\"-----BEGIN RSA PRIVATE KEY-----\\n{value}\\\"{value}\\n-----END RSA PRIVATE KEY-----\"}}"
        ),
    ];
    let fail_closed = m.mask_rules().len() - 1;
    for input in &inputs {
        let b = input.as_bytes();
        let out = m.mask_whole(b);
        assert!(only_spans_changed(b, &out), "{input}");
        assert!(!out.spans.is_empty(), "{input}");
        assert!(std::str::from_utf8(&out.bytes).is_ok(), "{input}");
        for s in out.spans.iter().filter(|s| s.rule != fail_closed) {
            let before = |at: usize| b[..at].iter().rev().take_while(|&&c| c == b'\\').count();
            let quote = (s.start..s.start + s.len).any(|at| b[at] == b'"' && before(at) % 2 == 0);
            assert!(!quote, "{input}: a span holds a quote");
            assert_eq!(
                before(s.start) % 2,
                0,
                "{input}: a span starts inside an escape"
            );
            let end = s.start + s.len;
            assert!(
                end == b.len() || before(end) % 2 == 0,
                "{input}: a span ends on an escape"
            );
        }
    }
    Ok(())
}

/// K11: a connector JSON field rule masks the value and keeps the quotes.
#[test]
fn a_connector_field_rule_masks_its_value() -> Res {
    let rule = MaskRule {
        kind: "amp_ws_token".into(),
        pattern: MaskPattern::JsonField {
            field: "wsToken".into(),
            value: FieldValue::String,
        },
    };
    let m = Masker::new(&[rule], Vec::new())?;
    let token = run(ALNUM, 12, 50);
    let input = format!(r#"{{"wsToken":"{token}","x":1}}"#);
    let out = m.mask_whole(input.as_bytes());
    assert_eq!(kinds(&m, &out), ["amp_ws_token"]);
    assert_eq!(
        String::from_utf8(out.bytes)?,
        format!(r#"{{"wsToken":"{}","x":1}}"#, "*".repeat(token.len()))
    );

    let codex = connector::load("codex-cli", None)?.mask;
    let m = Masker::new(&codex, Vec::new())?;
    let state = run(ALNUM, 10, 51);
    let input = format!(r#"{{"x-codex-turn-state": "{state}"}}"#);
    let out = m.mask_whole(input.as_bytes());
    assert_eq!(kinds(&m, &out), ["codex_turn_state"]);
    assert_eq!(
        String::from_utf8(out.bytes)?,
        format!(r#"{{"x-codex-turn-state": "{}"}}"#, "*".repeat(state.len()))
    );
    Ok(())
}

// ── the point 4 leak fix: Google `AQ.` keys, dotted shell values, provider prefixes ──────

/// The leaked case: a Google `AQ.` key, and every other provider key, bare, after `NAME=`, and
/// inside the JSON-escaped output of `env | sort` in the next request, whole and streamed.
/// Glued after a letter the guard drops it (PRD-05 section 4).
#[test]
fn provider_keys_are_masked_where_an_env_dump_leaks_them() -> Res {
    let m = masker()?;
    let mut rng = Rng(0xA0);
    for (kind, key, _) in provider_keys() {
        let out = m.mask_whole(format!("key {key} end").as_bytes());
        assert_eq!(kinds(&m, &out), [kind], "{kind}");
        assert_masks(&m, &format!("key {key} end"), &key);
        assert_masks(&m, &format!("PROVIDER_KEY_ENV={key}\n"), &key);
        let dump = format!("HOME=/home/u\nPROVIDER_KEY_ENV={key}\nCLI=1\nPATH=/usr/bin\n");
        let body = serde_json::json!({"contents": [{"role": "user", "parts": [
            {"functionResponse": {"name": "run_shell_command", "response": {"output": dump}}}
        ]}]})
        .to_string();
        assert!(body.contains(&format!(r"\nPROVIDER_KEY_ENV={key}\n")));
        assert_masks(&m, &body, &key);
        let whole = m.mask_whole(body.as_bytes());
        for max in [1, 7, 64] {
            let cuts = common::random_cuts(&mut rng, body.len(), max);
            let got = common::stream_in(
                &m,
                goalcup_format::StreamKind::HttpReq,
                body.as_bytes(),
                &cuts,
            );
            assert!(got == whole, "{kind} cuts {cuts:?}");
        }
        let out = m.mask_whole(format!("z{key} end").as_bytes());
        assert_eq!(&out.bytes[1..1 + key.len()], key.as_bytes(), "{kind} glued");
    }
    Ok(())
}

/// A dotted value after `=` with no space is starred through to its end, length kept. A value
/// that holds a key of a higher rule is starred whole all the same, and so is a Bedrock key
/// whose base64 a `bearer` match ends early. In front of a key the name stays raw.
#[test]
fn dotted_assignment_values_are_masked_whole() -> Res {
    let m = masker()?;
    let (a, b, c) = (run(B64URL, 20, 81), run(B64URL, 20, 82), run(B64URL, 9, 83));
    let (sk, jwt) = (key_of("openai_key", 0), key_of("jwt", 0));
    let bedrock = key_of("bedrock_key", 1);
    for (input, value) in [
        (format!("GEMINI_API_KEY={}", aq_key(84)), aq_key(84)),
        (format!("SECRET={a}.{b}.{c}\n"), format!("{a}.{b}.{c}")),
        (format!("token={a}.{sk} x"), format!("{a}.{sk}")),
        (format!("api_key={a}.{jwt}&x=1"), format!("{a}.{jwt}")),
        (
            format!("Authorization: Bearer {bedrock}\n"),
            bedrock.clone(),
        ),
    ] {
        assert_masks(&m, &input, &value);
        assert_eq!(m.mask_whole(input.as_bytes()).bytes.len(), input.len());
    }
    for input in [
        format!("api_key: {a}.{jwt}"),
        format!("api_key: \"{a}.{jwt}\""),
    ] {
        assert_masks(&m, &input, &a);
        assert_masks(&m, &input, &jwt);
    }
    let gh = key_of("github_token", 0);
    for (name, key) in [
        ("OPENAI_API_KEY=", &sk),
        ("GITHUB_TOKEN=", &gh),
        ("my token: ", &gh),
    ] {
        let input = format!("{name}{key}\n");
        let out = m.mask_whole(input.as_bytes());
        assert_eq!(&out.bytes[..name.len()], name.as_bytes(), "{input:?}");
        assert!(
            starred(&out, name.len()..name.len() + key.len()),
            "{input:?}"
        );
        assert_eq!(out.spans.len(), 1, "{input:?}");
    }
    // Code is the bulk of what is recorded: a member path stays raw after a spaced `=` or `:`,
    // after a quote, and as a keyword argument or call, even when a long segment holds a digit.
    for code in [
        "token = self.config.authentication_token",
        "secret = a.b.c",
        "token: a.b.c.d.e.f.g.h.i.j.k.l",
        "password: process.env.DATABASE_PASSWORD_PRODUCTION",
        "secret: google.cloud.secretmanager_v1beta1",
        "secret: \"google.cloud.secretmanager_v1beta1.Client\"",
        "api_key=os.environ.get(\"X\")",
        "client = OpenAI(api_key=settings.OPENAI_API_KEY_PRODUCTION)",
        "jwt.encode(payload, secret=settings.JWT_SIGNING_SECRET_KEY)",
        "token=base64.urlsafe_b64encode(os.urandom(32))",
        "password=hashlib.pbkdf2_hmac_sha256(pw, salt, 100000)",
        "client(api_key=config.anthropic_api_key_v1beta)",
        "f(api_key=settings.OPENAI_API_KEY_V2)",
        "f(token=self.config.oauth2_authentication_token)",
        "boto3.client(\"s3\", api_key=settings.AWS_S3_ACCESS_KEY_ID)",
        "jwt.encode(payload, secret=settings.JWT_HS256_SIGNING_SECRET)",
        "token=oauth2_session.fetch_access_token_v2()",
        "hmac.new(secret=config.HMAC_SHA256_SECRET_KEY)",
        "api_key=settings.OPENAI_API_KEY_V2_PRODUCTION, x",
        "token=self.config.get_oauth2_installation_token();",
    ] {
        assert_clear(&m, code);
    }
    let input = format!("secret: {a}.Then more words");
    let out = m.mask_whole(input.as_bytes());
    assert!(String::from_utf8(out.bytes)?.ends_with(".Then more words"));
    Ok(())
}

/// The Stripe pair (owner yes to PRD-00 question 3): test and restricted keys and webhook
/// secrets are starred bare, after a name, in code and in JSON escaped once and twice, and the
/// stream agrees at every split. Glued, too short or a prefix alone stays raw.
#[test]
fn stripe_test_keys_and_webhook_secrets_are_masked() -> Res {
    let m = masker()?;
    let sk = ["sk", "_test_", &run(ALNUM, 24, 90)].concat();
    let rk = ["rk", "_test_", &run(ALNUM, 24, 91)].concat();
    let live = ["sk", "_live_", &run(ALNUM, 24, 92)].concat();
    let wh = [
        "wh",
        "sec_",
        &run(ALNUM, 10, 93),
        "+",
        &run(ALNUM, 10, 94),
        "/",
        &run(ALNUM, 9, 95),
        "=",
    ]
    .concat();
    let name = "STRIPE_SECRET_KEY=";
    let input = format!("{name}{sk}\n");
    let out = m.mask_whole(input.as_bytes());
    assert_eq!(&out.bytes[..name.len()], name.as_bytes());
    assert!(starred(&out, name.len()..name.len() + sk.len()));
    assert_eq!(kinds(&m, &out), ["stripe_key"]);
    for key in [&rk, &live] {
        let out = m.mask_whole(format!("key = \"{key}\"").as_bytes());
        assert_eq!(kinds(&m, &out), ["stripe_key"], "{key}");
        assert_masks(&m, &format!("key = \"{key}\""), key);
    }
    let code = format!("const signing = '{wh}';\n");
    let out = m.mask_whole(code.as_bytes());
    assert_eq!(kinds(&m, &out), ["stripe_webhook_secret"]);
    let once = serde_json::json!({ "output": code }).to_string();
    let twice = serde_json::json!({ "content": once }).to_string();
    let env = format!("STRIPE_WEBHOOK_SECRET={wh}\n");
    for input in [&code, &once, &twice, &env] {
        assert_masks(&m, input, &wh);
    }
    let all = [code, once, twice, env, input].concat();
    let whole = m.mask_whole(all.as_bytes());
    for split in 0..=all.len() {
        let got = common::stream_in(
            &m,
            goalcup_format::StreamKind::Native,
            all.as_bytes(),
            &[split],
        );
        assert!(got == whole, "split {split}");
    }
    for raw in [
        format!("x{sk} "),
        format!("RK{rk} "),
        format!("my_{wh} "),
        ["sk", "_test_", &run(ALNUM, 15, 96), " "].concat(),
        ["wh", "sec_", &run(ALNUM, 23, 97), " "].concat(),
        "Paste your sk_test_ key and the whsec_ secret into the dashboard.".to_string(),
    ] {
        assert_clear(&m, &raw);
    }
    Ok(())
}

/// The short provider prefixes leave ordinary kebab and snake identifiers alone.
#[test]
fn provider_prefixes_leave_ordinary_identifiers_alone() -> Res {
    let m = masker()?;
    for text in [
        "x fk-orders-customer-id-references y",
        "call fw_update_firmware_image_v2(x)",
        "gsk_some_long_snake_case_name_here",
        "csk-cluster-shard-key-for-region-one",
        "csk_cluster_shard_key_for_region_one",
        "vck_validate_cache_key_before_write",
    ] {
        assert_clear(&m, text);
    }
    // `ABSK` after a `+` or `/` inside an image's base64 is not a Bedrock key, whole or
    // streamed: the rule needs the fixed start of the key's own base64.
    let blob = [run(B64, 2048, 90), "+ABSK".into(), run(B64, 20_000, 91)].concat();
    let input = format!("{{\"type\":\"image\",\"data\":\"{blob}\"}}");
    assert_clear(&m, &input);
    let cuts: Vec<usize> = (1..input.len() / 4096).map(|i| i * 4096).collect();
    let got = common::stream_in(
        &m,
        goalcup_format::StreamKind::HttpReq,
        input.as_bytes(),
        &cuts,
    );
    assert!(got.spans.is_empty() && got.bytes == input.as_bytes());
    Ok(())
}

/// The run credential `gcr_` plus 64 lowercase hex: masked bare and inside a JSON string;
/// one hex digit short stays raw.
#[test]
fn run_credential_is_masked() -> Res {
    let m = masker()?;
    let cred = ["gcr", "_", &run(b"0123456789abcdef", 64, 98)].concat();
    let bare = format!("the run credential is {cred} for this run");
    let json = serde_json::json!({ "x": cred }).to_string();
    for input in [&bare, &json] {
        assert_masks(&m, input, &cred);
        let out = m.mask_whole(input.as_bytes());
        assert_eq!(kinds(&m, &out), ["run_credential"], "{input}");
    }
    let short = ["gcr", "_", &run(b"0123456789abcdef", 63, 99), " "].concat();
    let out = m.mask_whole(short.as_bytes());
    assert!(!kinds(&m, &out).iter().any(|k| k == "run_credential"));
    Ok(())
}

/// MK-4: an armored PGP private key block (`gpg --export-secret-keys --armor`) is one
/// `private_key` block, starred whole; the text around it is untouched.
#[test]
fn a_pgp_private_key_block_is_starred() -> Res {
    let m = masker()?;
    let block = common::pgp_block("PRIVATE");
    let (before, after) = ("key follows:\n", "\nnext line\n");
    let input = format!("{before}{block}{after}");
    let out = m.mask_whole(input.as_bytes());
    assert_eq!(kinds(&m, &out), ["private_key"], "{input}");
    assert!(
        starred(&out, before.len()..before.len() + block.len()),
        "{input}"
    );
    assert_eq!(&out.bytes[..before.len()], before.as_bytes());
    assert_eq!(&out.bytes[before.len() + block.len()..], after.as_bytes());
    Ok(())
}

/// An armored PGP public key block, message or signature is no secret and stays raw.
#[test]
fn a_pgp_public_key_block_is_left_alone() -> Res {
    let m = masker()?;
    let public = common::pgp_block("PUBLIC");
    assert_clear(&m, &public);
    for kind in ["MESSAGE", "SIGNATURE"] {
        assert_clear(&m, &public.replace("PUBLIC KEY BLOCK", kind));
    }
    Ok(())
}
