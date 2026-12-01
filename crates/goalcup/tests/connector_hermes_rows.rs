//! Hermes native rows (point 4): none matches `state.db*`, whose search index holds text out of
//! context that masking cannot see, and none reaches a request dump; the delegation manifest and
//! task log are the only rows.

use std::fs;
use std::path::Path;

use goalcup::connector;
use goalcup::native::pattern::parse;
use goalcup::native::walk::{Row, Walker};
use goalcup::pipeline::Recorder;

#[test]
fn hermes_rows_take_no_state_database() {
    let c = connector::load("hermes-cli", None).unwrap();
    assert!(c.native.iter().all(|n| !n.pattern.starts_with("state.db")));

    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    fs::create_dir_all(home.join("sessions")).unwrap();
    fs::create_dir_all(home.join("cache/delegation/live/x")).unwrap();
    fs::write(home.join("cache/delegation/live/x/task-1.log"), b"log").unwrap();
    fs::write(home.join("sessions/request_dump_x.json"), b"{}").unwrap();
    fs::write(home.join("state.db"), b"SQLite format 3\0").unwrap();
    let home_s = home.to_str().unwrap();
    let rows: Vec<Row> = c
        .native
        .iter()
        .map(|n| Row {
            name: n.name.clone(),
            root: Path::new(&n.root.replace("{home}", home_s)).into(),
            pattern: parse(&n.pattern).unwrap(),
        })
        .collect();
    let (rec, _) = Recorder::for_tests(1 << 20);
    let found = Walker::default().pass(&rec, &rows).found;
    let names: Vec<String> = found
        .iter()
        .map(|f| rows[f.row].root.join(&f.rel).to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().any(|p| p.ends_with("task-1.log")), "{names:?}");
    assert!(
        !names
            .iter()
            .any(|p| p.contains("state.db") || p.contains("request_dump")),
        "{names:?}"
    );
}

#[test]
fn hermes_end_note_matches_the_verifier_text() {
    let c = connector::load("hermes-cli", None).unwrap();
    assert_eq!(
        c.end_note.as_deref(),
        Some("Subagents are shown by their task logs, not tied to individual calls.")
    );
}

/// Hermes's built-in routes on its OpenAI client, the trust fallback
/// (plugins/model-providers/*/__init__.py, read at v0.22.5 and v0.23.4). Routes on its Anthropic
/// client read no `ssl_ca_cert`, so they are not here.
const ROUTES: [&str; 31] = [
    "https://api.deepseek.com/v1",
    "https://ai-gateway.vercel.sh/v1",
    "https://openrouter.ai/api/v1",
    "https://inference-api.nousresearch.com/v1",
    "https://api.x.ai/v1",
    "https://api.z.ai/api/paas/v4",
    "https://api.fireworks.ai/inference/v1",
    "https://dashscope.aliyuncs.com/compatible-mode/v1",
    "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
    "https://integrate.api.nvidia.com/v1",
    "https://ollama.com/v1",
    "https://api.deepinfra.com/v1/openai",
    "https://api.novita.ai/openai/v1",
    "https://api.stepfun.ai/step_plan/v1",
    "https://coding-intl.dashscope.aliyuncs.com/v1",
    "https://coding.dashscope.aliyuncs.com/v1",
    "https://generativelanguage.googleapis.com/v1beta",
    "https://api.kilo.ai/api/gateway",
    "https://opencode.ai/zen/v1",
    "https://opencode.ai/zen/go/v1",
    "https://router.huggingface.co/v1",
    "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1",
    "https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1",
    "https://api.moonshot.ai/v1",
    "https://api.moonshot.cn/v1",
    "https://chatgpt.com/backend-api/codex",
    "https://api.arcee.ai/api/v1",
    "https://api.gmi-serving.com/v1",
    "https://api.xiaomimimo.com/v1",
    "https://api.actual.inc/v1",
    "https://tokenhub.tencentmaas.com/v1",
];

#[test]
fn hermes_trust_gives_every_address_the_run_bundle_and_records_it() {
    let c = connector::load("hermes-cli", None).unwrap();
    let t = c.ca_settings.as_ref().unwrap();
    assert_eq!(t.fallback, ROUTES);
    assert_eq!(
        (t.key.as_str(), t.value.as_str()),
        ("ssl_ca_cert", "${env:SSL_CERT_FILE}")
    );
    assert_eq!(t.file, "{home}/config.yaml");
    // Every address given the bundle is also a host hint, so its calls are decrypted and recorded.
    let hinted = |k: &String| {
        let k = k.replace("goalcup-trust", "*");
        c.host_hints.iter().any(|h| h.file == t.file && h.key == k)
    };
    for key in t.entries.iter().chain(&t.uses).chain([&t.add]) {
        assert!(hinted(key), "{key} is not a host hint");
    }
}

#[test]
fn hermes_trust_on_a_fresh_home_names_every_route_once() {
    let d = tempfile::tempdir().unwrap();
    let c = connector::load("hermes-cli", None).unwrap();
    let env = connector::Env {
        vars: [("PATH".to_string(), "/nowhere".to_string())].into(),
        workspace: d.path().join("workspace"),
        resume: false,
        run_start: std::time::SystemTime::now(),
        goalcup_home: d.path().join("goalcup"),
        server_host: "ingest.example.org".into(),
    };
    let home = d.path().join("home");
    drop(connector::plan(&c, &env, &home));
    let text = fs::read_to_string(home.join("config.yaml")).unwrap();
    let urls: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("    base_url: \""))
        .map(|l| l.trim_end_matches('"'))
        .collect();
    assert_eq!(urls, ROUTES, "{text}");
    assert_eq!(
        text.matches("  goalcup-trust-").count(),
        ROUTES.len(),
        "{text}"
    );
    let ca = "    ssl_ca_cert: \"${env:SSL_CERT_FILE}\"\n";
    assert_eq!(text.matches(ca).count(), ROUTES.len(), "{text}");
}
