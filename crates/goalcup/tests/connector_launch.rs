//! The harness environment (PRD-11 section 3): the participant's own variables pass through,
//! their proxy and CA variables are replaced, the code never sets the variables that turn TLS
//! checks off, and no secret file is read in the default build. Also the home lock and settings.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::SystemTime;

use goalcup::connector::{self, Env, LaunchPlan, Refusal};
use goalcup::native::pattern;

const PROXY_AND_CA: &[&str] = &[
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
    "NODE_EXTRA_CA_CERTS",
    "SSL_CERT_FILE",
    "REQUESTS_CA_BUNDLE",
];

const NEVER_SET: &[&str] = &[
    "SSL_CERT_DIR",
    "CURL_CA_BUNDLE",
    "NODE_TLS_REJECT_UNAUTHORIZED",
];

fn env(dir: &Path, extra: &[(&str, &str)]) -> Env {
    let mut vars: BTreeMap<String, String> = BTreeMap::new();
    vars.insert("PATH".into(), format!("{}:/usr/bin:/bin", dir.display()));
    vars.insert("OPENAI_API_KEY".into(), "participant-key-value".into());
    for name in PROXY_AND_CA {
        vars.insert((*name).into(), "participant-value".into());
    }
    for (name, value) in extra {
        vars.insert((*name).into(), (*value).into());
    }
    Env {
        vars,
        workspace: dir.join("workspace"),
        resume: false,
        run_start: SystemTime::now(),
        goalcup_home: dir.join("goalcup"),
        server_host: "ingest.example.org".into(),
    }
}

fn finished(id: &str, env: &Env, dir: &Path) -> LaunchPlan {
    let c = connector::load(id, None).unwrap();
    let home = dir.join("goalcup/homes").join(id);
    let mut plan = connector::plan(&c, env, &home);
    plan.finish_env(40123, &dir.join("run-ca.pem"), &dir.join("bundle.pem"));
    plan
}

#[test]
fn participant_keys_pass_and_proxy_and_ca_variables_are_ours() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let e = env(d, &[("CLAUDE_CODE_CERT_STORE", "participant-value")]);
    let plan = finished("claude-code-cli", &e, d);
    let v = &plan.env;

    assert_eq!(v["OPENAI_API_KEY"], "participant-key-value");
    assert!(!v.contains_key("CLAUDE_CODE_CERT_STORE"), "unset removes");
    for name in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        assert!(!v.contains_key(name), "{name} is removed");
    }
    let proxy = "http://127.0.0.1:40123";
    assert_eq!(v["HTTPS_PROXY"], proxy);
    assert_eq!(v["https_proxy"], proxy);
    assert_eq!(v["NO_PROXY"], "127.0.0.1,localhost,::1");
    assert_eq!(v["no_proxy"], "127.0.0.1,localhost,::1");
    assert_eq!(v["NODE_USE_ENV_PROXY"], "1");
    let run_ca = d.join("run-ca.pem").to_string_lossy().into_owned();
    let bundle = d.join("bundle.pem").to_string_lossy().into_owned();
    assert_eq!(v["NODE_EXTRA_CA_CERTS"], run_ca);
    assert_eq!(v["SSL_CERT_FILE"], bundle);
    assert_eq!(v["REQUESTS_CA_BUNDLE"], bundle);
    for name in NEVER_SET {
        assert!(!v.contains_key(*name), "{name} is never set by goalcup");
    }
    let home = d.join("goalcup/homes/claude-code-cli");
    assert_eq!(v["CLAUDE_CONFIG_DIR"], home.to_string_lossy());
    assert!(home.is_dir());
}

#[test]
fn tls_variables_the_participant_exported_pass_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let theirs = [
        ("SSL_CERT_DIR", "/their/certs"),
        ("CURL_CA_BUNDLE", "/their/bundle.pem"),
        ("NODE_TLS_REJECT_UNAUTHORIZED", "1"),
    ];
    let plan = finished("codex-cli", &env(d, &theirs), d);
    for (name, value) in theirs {
        assert_eq!(plan.env[name], value);
    }
}

#[test]
fn a_harness_ca_variable_gets_the_run_ca() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let plan = finished("codex-cli", &env(d, &[]), d);
    assert_eq!(
        plan.env["CODEX_CA_CERTIFICATE"],
        d.join("run-ca.pem").to_string_lossy()
    );
}

#[test]
fn codex_gets_no_dash_c_override() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for resume in [false, true] {
        let mut e = env(d, &[]);
        e.resume = resume;
        let plan = finished("codex-cli", &e, d);
        assert!(!plan.argv.iter().any(|a| a == "-c"), "{:?}", plan.argv);
        assert!(
            plan.argv
                .contains(&e.workspace.to_string_lossy().into_owned())
        );
    }
}

/// A token in every credential file a built-in connector names (`secret_files`) reaches no plan
/// field, no launch variable and no argument.
#[test]
fn no_secret_value_is_read_in_the_default_build() {
    const TOKEN: &str = "gcPlantedSecret7f3a9c";
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let e = env(d, &[]);
    let workspace = e.workspace.to_string_lossy();
    for (id, _) in connector::builtin::CONNECTORS {
        let home = d.join("goalcup/homes").join(id);
        for file in connector::load(id, None).unwrap().secret_files {
            let file = (file.replace("{home}", &home.to_string_lossy()))
                .replace("{workspace}", &workspace)
                .replace('*', "x");
            let path = Path::new(&file);
            assert!(path.starts_with(d), "{path:?}");
            // In the file's own format (JSON is also YAML), so a reader that parses it reads the
            // token.
            let body = match path.extension().and_then(|x| x.to_str()) {
                Some("toml") => format!("api_key = \"{TOKEN}\"\n"),
                None => format!("API_KEY={TOKEN}\n"), // `.env`
                _ => format!("{{\"api_key\": \"{TOKEN}\"}}\n"),
            };
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        let plan = finished(id, &e, d);
        assert!(!format!("{plan:?}").contains(TOKEN), "{id}");
        let held = |pem: &Vec<u8>| pem.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes());
        assert!(!plan.ca_files.iter().any(|(_, pem)| held(pem)), "{id}");
    }
}

/// The plan for a connector whose program, on `PATH`, runs `body`.
fn probe(d: &Path, body: &str) -> LaunchPlan {
    const FAKE: &str = "id = \"fake-cli\"\nname = \"T\"\nprogram = \"fakev\"\nchecked = \"2.0.0\"\n[[versions]]\nmatch = \"1.x\"\nargs = [\"one\"]\n";
    let (program, file) = (d.join("fakev"), d.join("fake-cli.toml"));
    std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(&file, FAKE).unwrap();
    let c = connector::load(file.to_str().unwrap(), None).unwrap();
    connector::plan(&c, &env(d, &[]), &d.join("home"))
}

#[test]
fn a_held_home_refuses_and_the_version_probe_never_holds_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let (d, e) = (dir.path(), env(dir.path(), &[]));
    let yaml = d.join("goalcup/homes/hermes-cli/config.yaml");
    let first = finished("hermes-cli", &e, d);
    assert!(d.join("goalcup/homes/hermes-cli.goalcup.lock").is_file());
    let text = std::fs::read_to_string(&yaml).unwrap();
    assert!(text.contains("updates:\n  check: false\n"), "{text}");
    std::fs::remove_file(&yaml).unwrap();
    let second = finished("hermes-cli", &e, d);
    let home = first.home.clone();
    assert_eq!(second.refusal, Some(Refusal::HomeLocked { home }));
    assert!(!second.lock.is_held() && !yaml.exists());
    drop((first, second));
    assert!(finished("hermes-cli", &e, d).lock.is_held());
    let plan = probe(d, "echo; echo '  fakeharness v2.1.0  '");
    let version = plan.harness_version.as_deref();
    assert_eq!(
        (version, &plan.refusal),
        (Some("fakeharness v2.1.0"), &None)
    );
    drop(plan);
    let plan = probe(d, "echo fakeharness 1.9.0");
    assert_eq!(plan.refusal, None);
    assert_eq!(
        (plan.argv.clone(), plan.version_row.as_deref()),
        (vec!["one".to_string()], Some("1.x"))
    );
    assert!(plan.version_notes.is_empty());
    drop(plan);
    // A long line is parsed whole and kept cut to 64 UTF-16 units.
    let plan = probe(d, &format!("echo fakev {} 1.9.0", "x".repeat(80)));
    let kept = plan.harness_version.as_deref().unwrap();
    assert_eq!((kept.len(), plan.version_row.as_deref()), (64, Some("1.x")));
    drop(plan);
    let plan = probe(d, "sleep 30");
    assert_eq!((plan.harness_version, plan.refusal), (None, None));
}

/// A version that cannot be read gets the base rules and is told so; it is never refused.
#[test]
fn the_unread_version_uses_the_base_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let plan = probe(dir.path(), "exit 1");
    assert_eq!((&plan.refusal, &plan.version_row), (&None, &None));
    assert!(plan.argv.is_empty());
    let say = "goalcup could not read fakev --version, so it used the rules for T 2.0.0.";
    assert_eq!(plan.version_notes, vec![say]);
}

/// A version line read but not understood is told as such, not as a line that could not be read.
#[test]
fn a_version_line_not_understood_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let plan = probe(dir.path(), "echo fakev nightly");
    assert_eq!(plan.harness_version.as_deref(), Some("fakev nightly"));
    let say = "goalcup could not understand the version line fakev --version printed, so it used \
        the rules for T 2.0.0.";
    assert_eq!(plan.version_notes, vec![say]);
}

/// A home-made loop starts bare and gets `--continue` on a resume, and is named by its program.
/// Its trace folder is its own, made at plan time, whatever the participant exported; any
/// `*.jsonl` below it is a session row that warns when absent, and nothing else is.
#[test]
fn a_home_made_loop_is_told_it_continues_and_its_jsonl_traces_are_session_rows() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let start = finished("homemade-cli", &env(d, &[]), d);
    assert!(start.argv.is_empty());
    drop(start); // the plan holds the home's lock
    let mut e = env(d, &[("GOALCUP_TRACE_DIR", "/elsewhere")]);
    e.resume = true;
    let plan = finished("homemade-cli", &e, d);
    assert_eq!(plan.argv, ["--continue"]);
    assert!(plan.connector.name.contains("homemade-agent"));
    let traces = Path::new(&plan.env["GOALCUP_TRACE_DIR"]);
    assert!(traces.starts_with(&plan.home) && traces.is_dir());
    let row = |rel: &str| {
        plan.native.0.iter().find(|r| {
            traces
                .join(rel)
                .strip_prefix(&r.root)
                .is_ok_and(|rest| pattern::parse(&r.pattern).unwrap().matches(rest))
        })
    };
    for rel in ["run.jsonl", "2026-12-05/sub/agent-1.jsonl"] {
        assert!(row(rel).is_some_and(|r| r.warn_missing), "{rel}");
    }
    assert!(row("run.log").is_none());
}

#[test]
fn settings_are_typed_keep_other_keys_and_never_follow_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let (d, home) = (dir.path(), dir.path().join("goalcup/homes/codex-cli"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "model = \"m\"\n").unwrap();
    drop(finished("codex-cli", &env(d, &[]), d));
    let toml = std::fs::read_to_string(home.join("config.toml"));
    let toml: toml::Table = toml.unwrap().parse().unwrap();
    let check = &toml["check_for_update_on_startup"];
    assert_eq!((check, toml["model"].as_str()), (&false.into(), Some("m")));
    let rows = connector::load("claude-code-cli", None).unwrap();
    let (rows, json) = (rows.no_prompts, home.join("settings.json"));
    // Comments and a trailing comma, as a JSONC-reading harness accepts them.
    std::fs::write(&json, "{ // c\n\"model\":\"m\",\"permissions\":{},}").unwrap();
    assert!(connector::write_settings(&home, &rows).is_empty());
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    assert_eq!(v["permissions"]["defaultMode"], "bypassPermissions");
    assert_eq!(v["skipDangerousModePermissionPrompt"], true);
    assert_eq!(v["model"], "m");
    std::fs::remove_file(&json).unwrap();
    std::os::unix::fs::symlink(d.join("target.json"), &json).unwrap();
    std::fs::write(d.join("target.json"), "{}").unwrap();
    assert_eq!(connector::write_settings(&home, &rows).len(), rows.len());
    assert_eq!(std::fs::read(d.join("target.json")).unwrap(), b"{}");
    // YAML: a 1.1 loader reads a bare `off` as a bool and a quoted "false" as a string.
    let hermes = connector::load("hermes-cli", None).unwrap();
    let mut rows = [hermes.no_prompts, hermes.update_off].concat();
    let mut row = rows[0].clone();
    (row.key, row.value) = ("telemetry.shared_metrics.enabled".into(), "true".into());
    rows.push(row.clone());
    (row.key, row.value) = ("telemetry.shared_metrics.send".into(), "false".into());
    rows.push(row);
    let yaml = home.join("config.yaml");
    let was = "approvals:\n  mode: off\n\n# updates\nupdates:\n  check: \"false\"\n\ntelemetry:\n  shared_metrics:\n    enabled: false\n    send: \"true\"\n";
    std::fs::write(&yaml, was).unwrap();
    assert!(connector::write_settings(&home, &rows).is_empty());
    let text = std::fs::read_to_string(&yaml).unwrap();
    let want = "approvals:\n  mode: \"off\"\n\n# updates\nupdates:\n  check: false\n\ntelemetry:\n  shared_metrics:\n    enabled: true\n    send: false\n";
    assert_eq!(text, want);
    assert!(connector::write_settings(&home, &rows).is_empty());
    assert_eq!(std::fs::read_to_string(&yaml).unwrap(), text);
}

#[test]
fn with_home_swapped_a_login_shell_finds_goalcup() {
    let dir = tempfile::tempdir().unwrap();
    let (d, bin) = (dir.path(), dir.path().join("bin"));
    std::fs::create_dir_all(&bin).unwrap();
    let fake = bin.join("goalcup");
    std::fs::write(&fake, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let file = d.join("home-swap.toml");
    let toml = "id = \"home-swap\"\nname = \"H\"\nprogram = \"sh\"\nhome = { HOME = \"{home}\" }\n";
    std::fs::write(&file, toml).unwrap();
    let c = connector::load(file.to_str().unwrap(), None).unwrap();
    let (e, home, profile) = (env(&bin, &[]), d.join("home"), d.join("home/.profile"));
    let found = |plan: LaunchPlan| {
        let mut sh = std::process::Command::new("sh");
        // PATH reset as Debian's /etc/profile does: only `.profile` can put the handed one back.
        sh.env_clear().envs(&plan.env).env("PATH", "/usr/bin:/bin");
        let out = sh
            .args(["-lc", "command -v goalcup"])
            .output()
            .unwrap()
            .stdout;
        String::from_utf8(out).unwrap()
    };
    let want = format!("{}\n", fake.display());
    assert!(found(connector::plan(&c, &e, &home)).ends_with(&want));
    // goalcup's own `.profile` is replaced; anything else is kept.
    let header = std::fs::read_to_string(&profile).unwrap();
    let header = header.lines().next().unwrap().to_owned();
    std::fs::write(&profile, format!("{header}\nexport PATH=/nowhere\n")).unwrap();
    assert!(found(connector::plan(&c, &e, &home)).ends_with(&want));
    std::fs::write(&profile, "# mine\n").unwrap();
    drop(connector::plan(&c, &e, &home));
    assert_eq!(std::fs::read_to_string(&profile).unwrap(), "# mine\n");
}

/// A connector whose `ca_settings` reads `{home}/config.yaml` as Hermes's does, and one plan of it
/// on `home` holding `config` (none when `None`); the plan is dropped, so the home is free again.
fn trusted(d: &Path, config: Option<&str>) -> (LaunchPlan, String) {
    let file = d.join("trust-cli.toml");
    let toml = "id = \"trust-cli\"\nname = \"T\"\nprogram = \"true\"\n\
        host_hints = [{ file = \"{home}/config.yaml\", key = \"model.base_url\" }, \
        { file = \"{home}/config.yaml\", key = \"providers.*.base_url\" }]\n[ca_settings]\n\
        file = \"{home}/config.yaml\"\n\
        entries = [\"custom_providers.*.base_url\", \"providers.*.base_url\"]\n\
        uses = [\"model.base_url\"]\nadd = \"providers.*.base_url\"\nkey = \"ssl_ca_cert\"\n\
        value = \"${env:SSL_CERT_FILE}\"\n\
        fallback = [\"https://api.deepseek.com/v1\", \"https://openrouter.ai/api/v1\"]\n";
    std::fs::write(&file, toml).unwrap();
    let c = connector::load(file.to_str().unwrap(), None).unwrap();
    let home = d.join("home");
    std::fs::create_dir_all(&home).unwrap();
    if let Some(text) = config {
        std::fs::write(home.join("config.yaml"), text).unwrap();
    }
    let plan = connector::plan(&c, &env(d, &[]), &home);
    let text = std::fs::read_to_string(home.join("config.yaml")).unwrap_or_default();
    (plan, text)
}

const CA: &str = "    ssl_ca_cert: \"${env:SSL_CERT_FILE}\"\n";

#[test]
fn trust_rows_fall_back_to_the_routes_once() {
    let dir = tempfile::tempdir().unwrap();
    let (plan, text) = trusted(dir.path(), None);
    for (name, url) in [
        ("api-deepseek-com-v1", "https://api.deepseek.com/v1"),
        ("openrouter-ai-api-v1", "https://openrouter.ai/api/v1"),
    ] {
        let entry = format!("  goalcup-trust-{name}:\n    base_url: \"{url}\"\n{CA}");
        assert!(text.contains(&entry), "{text}");
    }
    assert!(
        plan.log.iter().all(|l| !l.contains("ca_settings")),
        "{:?}",
        plan.log
    );
    drop(plan);
    // The second start writes nothing: the bytes are equal.
    let (_, again) = trusted(dir.path(), Some(&text));
    assert_eq!(again, text);
}

#[test]
fn a_custom_endpoint_entry_gets_the_bundle_and_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    // As Hermes's setup saves a custom endpoint: a list item at its key's indent.
    let config = "model:\n  provider: custom\n  base_url: https://llm.example.net/v1\n\
        custom_providers:\n- name: mine\n  base_url: https://llm.example.net/v1\n  model: m\n";
    let (plan, text) = trusted(dir.path(), Some(config));
    let want = "custom_providers:\n- name: mine\n  base_url: https://llm.example.net/v1\n  model: m\n  \
        ssl_ca_cert: \"${env:SSL_CERT_FILE}\"\n";
    assert!(text.ends_with(want), "{text}");
    assert!(
        !text.contains("goalcup-trust"),
        "no second entry, no fallback: {text}"
    );
    // Not on the shared list, still decrypted and recorded as a config host.
    let decided = plan.hosts.decide("llm.example.net");
    assert!(
        matches!(decided, connector::Decision::Listed { .. }),
        "{decided:?}"
    );
}

#[test]
fn a_custom_base_url_without_an_entry_gets_one() {
    let dir = tempfile::tempdir().unwrap();
    let config = "model:\n  provider: custom\n  base_url: https://llm.example.net/v1\n\
        providers:\n  mine:\n    base_url: https://other.example.org/v1\n    ssl_ca_cert: /mine.pem\n  \
        blank:\n    base_url: https://other.example.org/v2\n    ssl_ca_cert: \"\"\n";
    let (_, text) = trusted(dir.path(), Some(config));
    let entry = format!(
        "  goalcup-trust-llm-example-net-v1:\n    base_url: \"https://llm.example.net/v1\"\n{CA}"
    );
    assert!(text.contains(&entry), "{text}");
    // A participant entry whose own CA cannot be read is left as it is.
    assert!(
        text.contains(
            "  mine:\n    base_url: https://other.example.org/v1\n    ssl_ca_cert: /mine.pem\n"
        ),
        "{text}"
    );
    // An empty CA is not the participant's own: it gets the bundle.
    assert!(
        text.contains(&format!(
            "  blank:\n    base_url: https://other.example.org/v2\n{CA}"
        )),
        "{text}"
    );
    assert!(!text.contains("deepseek"), "no fallback: {text}");
}

#[test]
fn trust_rows_skip_a_flow_map_and_log() {
    let dir = tempfile::tempdir().unwrap();
    let (plan, text) = trusted(dir.path(), Some("providers: {}\n"));
    let skipped = |l: &String| l.starts_with("ca_settings not written: ");
    assert!(plan.log.iter().any(skipped), "{:?}", plan.log);
    assert_eq!(text, "providers: {}\n");
    assert!(plan.refusal.is_none());
}

#[test]
fn a_host_left_undecrypted_keeps_the_os_trust() {
    let dir = tempfile::tempdir().unwrap();
    // A custom_providers entry no host hint names: goalcup does not decrypt it, so writes nothing.
    let config = "custom_providers:\n- name: lan\n  base_url: https://lan.example.net/v1\n";
    let (_, text) = trusted(dir.path(), Some(config));
    assert!(
        !text.contains("lan.example.net/v1\n  ssl_ca_cert"),
        "{text}"
    );
}

/// Two addresses that differ only in punctuation get two `goalcup-trust-*` entries, and a second
/// start writes nothing.
#[test]
fn trust_names_never_collide() {
    let dir = tempfile::tempdir().unwrap();
    let (d, e) = (dir.path(), env(dir.path(), &[]));
    let home = d.join("goalcup/homes/hermes-cli");
    std::fs::create_dir_all(&home).unwrap();
    let config = "model:\n  base_url: https://llm.example.net/v.1\n\
        delegation:\n  base_url: https://llm.example.net/v-1\n";
    std::fs::write(home.join("config.yaml"), config).unwrap();
    drop(finished("hermes-cli", &e, d));
    let text = std::fs::read_to_string(home.join("config.yaml")).unwrap();
    let keys: Vec<&str> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("goalcup-trust-"))
        .collect();
    assert_eq!(keys.len(), 2, "{text}");
    assert_ne!(keys[0], keys[1], "{text}");
    for url in ["https://llm.example.net/v.1", "https://llm.example.net/v-1"] {
        assert!(
            text.contains(&format!("    base_url: \"{url}\"\n")),
            "{text}"
        );
    }
    drop(finished("hermes-cli", &e, d));
    assert_eq!(
        std::fs::read_to_string(home.join("config.yaml")).unwrap(),
        text
    );
}

/// An entry with its own CA on a decrypted host keeps it and trusts the run CA too: it points at a
/// file in the isolated home holding its CA, then the run bundle. The participant's file is never
/// changed, and a second start leaves config.yaml as it is.
#[test]
fn an_entry_with_its_own_ca_gets_both_in_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let (d, e) = (dir.path(), env(dir.path(), &[]));
    let home = d.join("goalcup/homes/hermes-cli");
    std::fs::create_dir_all(&home).unwrap();
    let mine = d.join("mine.pem");
    std::fs::write(&mine, "MINE CERT\n").unwrap();
    std::fs::write(d.join("bundle.pem"), "RUN BUNDLE\n").unwrap();
    let config = format!(
        "custom_providers:\n- name: mine\n  base_url: https://llm.example.net/v1\n  \
        ssl_ca_cert: {}\n",
        mine.display()
    );
    std::fs::write(home.join("config.yaml"), &config).unwrap();
    let plan = finished("hermes-cli", &e, d);
    assert!(
        plan.log.iter().all(|l| !l.contains("ca_settings")),
        "{:?}",
        plan.log
    );
    drop(plan);
    let text = std::fs::read_to_string(home.join("config.yaml")).unwrap();
    let ca = text
        .lines()
        .find_map(|l| l.strip_prefix("  ssl_ca_cert: \""))
        .map(|l| l.trim_end_matches('"').to_string())
        .unwrap_or_else(|| panic!("{text}"));
    assert!(Path::new(&ca).starts_with(&home), "{ca}");
    assert_eq!(
        std::fs::read_to_string(&ca).unwrap(),
        "MINE CERT\nRUN BUNDLE\n"
    );
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "MINE CERT\n");
    drop(finished("hermes-cli", &e, d));
    assert_eq!(
        std::fs::read_to_string(home.join("config.yaml")).unwrap(),
        text
    );
    assert_eq!(
        std::fs::read_to_string(&ca).unwrap(),
        "MINE CERT\nRUN BUNDLE\n"
    );
}

/// An own CA written `~/...` is under the participant's HOME, and a relative one is beside
/// config.yaml: both are read and combined with the run bundle.
#[test]
fn an_own_ca_path_from_home_or_relative_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let user = d.join("user");
    let e = env(d, &[("HOME", user.to_str().unwrap())]);
    let home = d.join("goalcup/homes/hermes-cli");
    std::fs::create_dir_all(home.join("certs")).unwrap();
    std::fs::create_dir_all(user.join("certs")).unwrap();
    std::fs::write(user.join("certs/a.pem"), "HOME CERT\n").unwrap();
    std::fs::write(home.join("certs/b.pem"), "RELATIVE CERT\n").unwrap();
    std::fs::write(d.join("bundle.pem"), "RUN BUNDLE\n").unwrap();
    let config = "custom_providers:\n- name: a\n  base_url: https://llm.example.net/v1\n  \
        ssl_ca_cert: ~/certs/a.pem\n- name: b\n  base_url: https://llm.example.net/v2\n  \
        ssl_ca_cert: certs/b.pem\n";
    std::fs::write(home.join("config.yaml"), config).unwrap();
    let plan = finished("hermes-cli", &e, d);
    assert!(
        plan.log.iter().all(|l| !l.contains("ca_settings")),
        "{:?}",
        plan.log
    );
    drop(plan);
    let text = std::fs::read_to_string(home.join("config.yaml")).unwrap();
    let cas: Vec<String> = text
        .lines()
        .filter_map(|l| l.strip_prefix("  ssl_ca_cert: \""))
        .map(|l| std::fs::read_to_string(l.trim_end_matches('"')).unwrap())
        .collect();
    assert_eq!(
        cas,
        ["HOME CERT\nRUN BUNDLE\n", "RELATIVE CERT\nRUN BUNDLE\n"],
        "{text}"
    );
}

/// Each address goalcup could not give its certificate is one plain start line (point 6): an own
/// CA that cannot be read, and `providers: null`.
#[test]
fn an_address_left_without_the_certificate_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let (d, e) = (dir.path(), env(dir.path(), &[]));
    let home = d.join("goalcup/homes/hermes-cli");
    std::fs::create_dir_all(&home).unwrap();
    let say = |url: &str| {
        format!(
            "goalcup could not add its certificate for {url} in Hermes's config.yaml; calls to it \
            may fail on macOS."
        )
    };
    let config = "custom_providers:\n- name: mine\n  base_url: https://llm.example.net/v1\n  \
        ssl_ca_cert: /nowhere/mine.pem\n";
    std::fs::write(home.join("config.yaml"), config).unwrap();
    let plan = finished("hermes-cli", &e, d);
    assert_eq!(plan.trust_notes, vec![say("https://llm.example.net/v1")]);
    drop(plan);
    let config = "providers: null\nmodel:\n  base_url: https://openrouter.ai/api/v1\n";
    std::fs::write(home.join("config.yaml"), config).unwrap();
    let plan = finished("hermes-cli", &e, d);
    assert_eq!(plan.trust_notes, vec![say("https://openrouter.ai/api/v1")]);
    drop(plan);
    std::fs::write(home.join("config.yaml"), "").unwrap();
    assert!(finished("hermes-cli", &e, d).trust_notes.is_empty());
}

/// Claude Code and Gemini CLI never join the participant's editor: Claude Code's auto-connect and
/// extension install are off whatever the terminal exports, and Gemini's `ide` settings are
/// written off at every start, undoing a yes given to its nudge.
#[test]
fn no_launch_joins_the_participants_editor() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let e = env(
        d,
        &[
            ("CLAUDE_CODE_AUTO_CONNECT_IDE", "true"),
            ("CLAUDE_CODE_SSE_PORT", "45678"),
        ],
    );
    let v = finished("claude-code-cli", &e, d).env;
    assert_eq!(v["CLAUDE_CODE_AUTO_CONNECT_IDE"], "false");
    assert_eq!(v["CLAUDE_CODE_IDE_SKIP_AUTO_INSTALL"], "1");
    let settings = d.join("goalcup/homes/gemini-cli/.gemini/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, r#"{"ide":{"enabled":true},"model":"m"}"#).unwrap();
    drop(finished("gemini-cli", &e, d));
    let s: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert_eq!(
        (&s["ide"]["enabled"], &s["ide"]["hasSeenNudge"], &s["model"]),
        (&false.into(), &true.into(), &"m".into())
    );
}

/// Each start and continue uses the harness's documented form. A bare `goose` sets up a new home,
/// and `session --resume` reopens its last session. Hermes resumes the newest session of the
/// workspace, not a terminal's breadcrumb, and stays in the run's folder. Droid's `--resume` takes
/// the last one.
#[test]
fn a_continue_uses_each_harness_s_documented_resume_form() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for (id, start, resume) in [
        ("goose-cli", vec![], vec!["session", "--resume"]),
        (
            "hermes-cli",
            vec!["chat"],
            vec!["chat", "--resume", "latest", "--no-restore-cwd"],
        ),
        ("droid-cli", vec![], vec!["--resume"]),
    ] {
        let mut e = env(d, &[]);
        assert_eq!(finished(id, &e, d).argv, start, "{id} start");
        e.resume = true;
        assert_eq!(finished(id, &e, d).argv, resume, "{id} continue");
    }
}

/// Git never asks for a login in the terminal the harness draws on. Nothing of the participant's
/// git or SSH login is removed: the SSH agent socket, an askpass program and the tokens Copilot
/// signs in with pass (P1-container-run-5, decision 6).
#[test]
fn git_never_prompts_in_the_terminal_and_the_login_passes() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let theirs = [
        ("GIT_TERMINAL_PROMPT", "1"),
        ("SSH_AUTH_SOCK", "/tmp/agent.sock"),
        ("GIT_ASKPASS", "/usr/bin/participant-askpass"),
        ("GH_TOKEN", "participant-gh-token"),
        ("GITHUB_TOKEN", "participant-github-token"),
    ];
    let plan = finished("copilot-cli", &env(d, &theirs), d);
    let v = &plan.env;
    assert_eq!(v["GIT_TERMINAL_PROMPT"], "0");
    for (name, value) in &theirs[1..] {
        assert_eq!(v[*name], *value, "{name}");
    }
}

/// A connector's `env` values fill `{home}` and `{workspace}` as its `home` values do; a value
/// with neither is kept as written.
#[test]
fn env_values_fill_home_and_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let file = d.join("env-cli.toml");
    let toml = "id = \"env-cli\"\nname = \"T\"\nprogram = \"true\"\n\
        env = { TRACES = \"{home}/traces\", WORK = \"{workspace}/app\", SWITCH = \"1\" }\n";
    std::fs::write(&file, toml).unwrap();
    let c = connector::load(file.to_str().unwrap(), None).unwrap();
    let (e, home) = (env(d, &[]), d.join("home"));
    let plan = connector::plan(&c, &e, &home);
    let v = &plan.env;
    assert_eq!(v["TRACES"], home.join("traces").to_string_lossy());
    assert_eq!(v["WORK"], e.workspace.join("app").to_string_lossy());
    assert_eq!(v["SWITCH"], "1");
}

/// OpenClaw's agent works in the participant's project folder, not in a workspace inside its
/// isolated home, even when the participant exported another one (G27).
#[test]
fn openclaw_works_in_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let e = env(d, &[("OPENCLAW_WORKSPACE_DIR", "/elsewhere")]);
    let plan = finished("openclaw-cli", &e, d);
    assert_eq!(
        plan.env["OPENCLAW_WORKSPACE_DIR"],
        e.workspace.to_string_lossy()
    );
}

/// Gemini CLI and Qwen Code stay out of their sandbox, which would run the whole CLI in a
/// container without the proxy, even when the participant exported one.
#[test]
fn gemini_and_qwen_run_outside_their_sandbox() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for (id, name) in [
        ("gemini-cli", "GEMINI_SANDBOX"),
        ("qwen-cli", "QWEN_SANDBOX"),
    ] {
        let plan = finished(id, &env(d, &[(name, "true")]), d);
        assert_eq!(plan.env[name], "false", "{id}");
    }
}

/// Variables that switch capture off (RULES, "During the run") or move config out of the
/// isolated home never reach the harness, even when the participant exported them.
#[test]
fn variables_that_switch_capture_off_never_reach_the_harness() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for (id, names) in [
        ("claude-code-cli", &["CLAUDE_CODE_SKIP_PROMPT_HISTORY"][..]),
        (
            "hermes-cli",
            &["HERMES_SAFE_MODE", "HERMES_IGNORE_USER_CONFIG"],
        ),
        (
            "opencode-cli",
            &[
                "OPENCODE_PURE",
                "OPENCODE_DISABLE_PROJECT_CONFIG",
                "OPENCODE_CONFIG",
                "OPENCODE_CONFIG_DIR",
                "OPENCODE_CONFIG_CONTENT",
            ],
        ),
        (
            "kilo-cli",
            &["KILO_CONFIG", "KILO_CONFIG_DIR", "KILO_CONFIG_CONTENT"],
        ),
    ] {
        let planted: Vec<(&str, &str)> = names.iter().map(|n| (*n, "1")).collect();
        let v = finished(id, &env(d, &planted), d).env;
        for name in names {
            assert!(!v.contains_key(*name), "{id}: {name}");
        }
    }
}

/// An empty proxy variable the participant exported is replaced by the recorder's proxy.
#[test]
fn an_empty_exported_proxy_is_replaced_by_the_recorder_s() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let plan = finished("codex-cli", &env(d, &[("https_proxy", "")]), d);
    assert_eq!(plan.env["https_proxy"], "http://127.0.0.1:40123");
}
