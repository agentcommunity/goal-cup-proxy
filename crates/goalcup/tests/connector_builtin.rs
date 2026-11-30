//! Every connector file is built in and loads; no native row snapshots a key file (point 4);
//! the loader refuses what PRD-11 section 2 refuses.

use std::path::{Path, PathBuf};

use goalcup::connector::{self, ConnectorError, HostList, Source, builtin, hosts};
use goalcup::native::pattern;

fn connectors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../connectors")
}

/// The connector ids: the file stems of `connectors/*.toml`, leaving out the two list files.
fn file_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(connectors_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .filter(|stem| stem != "model-hosts" && stem != "tiers")
        .collect();
    ids.sort();
    ids
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(bytes))
}

#[test]
fn every_connector_file_is_built_in_and_loads_by_its_id() {
    let ids = file_ids();
    assert!(!ids.is_empty());
    assert_eq!(
        builtin::CONNECTORS.len(),
        ids.len(),
        "the connectors/*.toml glob and the file list disagree"
    );
    assert_eq!(
        builtin::CONNECTORS.iter().map(|c| c.0).collect::<Vec<_>>(),
        ids
    );
    for id in &ids {
        let c = connector::load(id, None).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(&c.id, id, "file stem equals id");
        let bytes = std::fs::read(connectors_dir().join(format!("{id}.toml"))).unwrap();
        assert_eq!(
            c.sha256,
            sha256_hex(&bytes),
            "{id}: built-in bytes are the file's"
        );
        assert_eq!(c.source, connector::ConnectorSource::Builtin);
    }
}

#[test]
fn a_program_name_picks_its_connector() {
    let id = |arg: &str| connector::load(arg, None).unwrap().id;
    assert_eq!(id("claude"), "claude-code-cli");
    assert_eq!(id("codex"), "codex-cli");
    assert_eq!(id("claude-code-cli"), "claude-code-cli");
    // OpenCode 1 and 2 are one connector; the old 2.x id still loads it.
    assert_eq!(id("opencode"), "opencode-cli");
    assert_eq!(id("opencode2-cli"), "opencode-cli");
    // An old id without its `-cli`, as `--harness opencode2`.
    assert_eq!(id("opencode2"), "opencode-cli");
    assert_eq!(id("homemade"), "homemade-cli");
    assert_eq!(id("homemade-agent"), "homemade-cli");
}

/// Point 7: every name a connector answers to (its id, its id less `-cli`, its `program`, and
/// each old id with and without `-cli`) picks that connector. A new connector file can never make
/// another harness's short name ambiguous or take it over, and setup finds each program once.
#[test]
fn every_name_of_a_connector_picks_it() {
    for id in file_ids() {
        let c = connector::load(&id, None).unwrap();
        let mut names = vec![c.program.clone()];
        for name in std::iter::once(&c.id).chain(&c.old_ids) {
            names.push(name.clone());
            names.extend(name.strip_suffix("-cli").map(str::to_owned));
        }
        for name in names {
            let got = connector::load(&name, None).map(|c| c.id);
            let got = got.map_err(|e| e.to_string());
            assert_eq!(got, Ok(id.clone()), "`{name}` is a name of {id}");
        }
    }
}

#[test]
fn an_unknown_id_lists_every_valid_id() {
    let e = connector::load("nonesuch", None).unwrap_err().to_string();
    for (id, _) in builtin::CONNECTORS {
        assert!(e.contains(id), "{e}");
    }
}

#[test]
fn the_shared_host_list_parses() {
    let bytes = std::fs::read(connectors_dir().join("model-hosts.toml")).unwrap();
    let hosts = HostList::from_file(&bytes, "model-hosts.toml").unwrap();
    assert_eq!(hosts.sha256(), sha256_hex(&bytes));
    let shared = hosts.lists()["shared"].as_array().unwrap().clone();
    assert!(!shared.is_empty());
    for entry in shared {
        let name = entry["host"].as_str().unwrap();
        assert!(hosts::check(name, Source::Shared).is_ok(), "{name}");
    }
}

fn resolve(template: &str) -> String {
    template
        .replace("{home}", "/h")
        .replace("{workspace}", "/w")
}

/// True when some native row of `c` would read `file`: its resolved root plus `/` prefixes the
/// resolved file and its pattern may take the rest (a `*` in the file's name stands for any
/// name).
fn takes(c: &connector::Connector, file: &str) -> bool {
    let file = resolve(file);
    c.native.iter().any(|row| {
        file.strip_prefix(&format!("{}/", resolve(&row.root)))
            .is_some_and(|rest| {
                let (dir, name) = rest.rsplit_once('/').unwrap_or(("", rest));
                pattern::parse(&row.pattern)
                    .unwrap()
                    .may_take(Path::new(dir), name)
            })
    })
}

#[test]
fn no_native_row_reads_a_key_file() {
    for id in file_ids() {
        let c = connector::load(&id, None).unwrap();
        for secret in &c.secret_files {
            assert!(
                !takes(&c, secret),
                "{id}: a native row would read key file {secret}"
            );
        }
    }
}

/// Databases that no reader uses and masking cannot see are not copied: Copilot's search index
/// and Codex's logs database. Codex keeps its state database.
#[test]
fn no_native_row_takes_an_index_or_a_log_database() {
    let load = |id| connector::load(id, None).unwrap();
    assert!(!takes(&load("copilot-cli"), "{home}/session-store.db"));
    assert!(takes(
        &load("copilot-cli"),
        "{home}/session-state/s/events.jsonl"
    ));
    assert!(!takes(&load("codex-cli"), "{home}/logs_2.sqlite-wal"));
    assert!(takes(&load("codex-cli"), "{home}/state_5.sqlite"));
}

/// A long paste into Codex's `/goal` goes to a file in its home, and the goal is a pointer to it:
/// both goal files are recorded, the images Codex copies beside them are not.
#[test]
fn codex_goal_files_are_recorded() {
    let codex = connector::load("codex-cli", None).unwrap();
    assert!(takes(&codex, "{home}/attachments/u1/pasted-text-1.txt"));
    assert!(takes(&codex, "{home}/attachments/u1/goal-objective.md"));
    assert!(!takes(&codex, "{home}/attachments/u1/image-1.png"));
}

fn load_text(text: &str) -> Result<connector::Connector, connector::ConnectorError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test-cli.toml");
    std::fs::write(&path, text).unwrap();
    connector::load(path.to_str().unwrap(), None)
}

#[test]
fn a_connector_file_loads_from_disk() {
    let c = load_text("id = \"test-cli\"\nname = \"Test\"\nprogram = \"test\"\n").unwrap();
    assert_eq!(c.source, connector::ConnectorSource::File);
}

#[test]
fn a_usage_table_loads() {
    load_text("id = \"test-cli\"\nname = \"Test\"\nprogram = \"test\"\n[usage]\nthread = [\"x-session-id\"]\njoin = \"thread\"\n").unwrap();
}

#[test]
fn duplicate_native_row_names_are_refused() {
    let text = r#"
id = "test-cli"
name = "Test"
program = "test"
native = [
  { name = "a", root = "{home}", pattern = "*.jsonl" },
  { name = "a", root = "{home}/other", pattern = "*.log" },
]
"#;
    assert!(load_text(text).is_err());
}

/// Connector data never reaches outside the isolated home or the workspace (AGENTS.md: nothing
/// is written into the participant's real harness folders), and never takes a variable the code
/// sets (a CA or proxy variable pointed elsewhere would break every tunnel, point 3). Settings
/// are written into the isolated home only; a native pattern passes PRD-04's check.
#[test]
fn connector_data_stays_in_its_home_and_off_the_code_variables() {
    let refused = [
        "home = { X = \"{home}/../../.claude\" }",
        "home = { X = \"{home}/a/./b\" }",
        "native = [{ name = \"a\", root = \"{home}/../../.claude/projects\", pattern = \"*.jsonl\" }]",
        "update_off = [{ file = \"{home}/../../.codex/config.toml\", key = \"a\", value = \"b\" }]",
        "secret_files = [\"{workspace}/../x.json\"]",
        "no_prompts = [{ file = \"{workspace}/x.json\", key = \"a\", value = \"b\" }]",
        "update_off = [{ file = \"{workspace}/x.json\", key = \"a\", value = \"b\" }]",
        "native = [{ name = \"a\", root = \"{home}\", pattern = \"logs/**\" }]",
        "skills_dir = \"{workspace}/skills\"",
        "skills_dir = \"{home}/../../skills\"",
        "skills_dir = \"{home}//skills\"",
        "ca_env = [\"SSL_CERT_FILE\"]",
        "ca_env = [\"HTTPS_PROXY\"]",
        "ca_env = [\"HOME\"]",
        "home = { HTTPS_PROXY = \"{home}/x\" }",
        "home = { NODE_EXTRA_CA_CERTS = \"{home}/x\" }",
        "env = { NODE_TLS_REJECT_UNAUTHORIZED = \"0\" }",
        "env = { SSL_CERT_DIR = \"/x\" }",
        "no_prompts_args = [\"{home}/x\"]",
        "env = { GIT_TERMINAL_PROMPT = \"1\" }",
    ];
    let head = "id = \"test-cli\"\nname = \"Test\"\nprogram = \"test\"\n";
    for body in refused {
        let got = load_text(&format!("{head}{body}\n"));
        assert!(matches!(got, Err(ConnectorError::Invalid { .. })), "{body}");
    }
    load_text(&format!(
        "{head}home = {{ HOME = \"{{home}}\", XDG_CONFIG_HOME = \"{{home}}/.config\" }}\n"
    ))
    .unwrap();
}

/// The lines every test connector file starts with.
const HEAD: &str = "id = \"test-cli\"\nname = \"Test\"\nprogram = \"test\"\n";

/// The key a connector file is refused at; the error never quotes `value`, the text refused,
/// which is in `body`.
fn refused_at(body: &str, value: &str) -> String {
    assert!(body.contains(value), "{body}: no {value} in it");
    let Err(e) = load_text(&format!("{HEAD}{body}\n")) else {
        panic!("{body}: loaded");
    };
    assert!(!e.to_string().contains(value), "{e}");
    match e {
        ConnectorError::Invalid { key, .. } => key,
        other => panic!("{body}: {other}"),
    }
}

/// Point 4: the loader refuses a native row that would read a key file, in a connector file too.
#[test]
fn a_connector_file_whose_native_row_reads_a_key_file_is_refused() {
    let body = "secret_files = [\"{home}/keys/*.json\"]\n\
                native = [{ name = \"a\", root = \"{home}\", pattern = \"**/*.json\" }]";
    assert_eq!(refused_at(body, "keys/"), "native[0]");
}

/// Point 4: a `[[versions]]` row's native rows pass the same rule.
#[test]
fn a_version_row_whose_native_row_reads_a_key_file_is_refused() {
    let body = "secret_files = [\"{home}/auth.json\"]\n\
                native = [{ name = \"a\", root = \"{home}/logs\", pattern = \"*.jsonl\" }]\n\
                [[versions]]\nmatch = \"1.x\"\n\
                native = [{ name = \"a\", root = \"{home}\", pattern = \"*.json\" }]";
    assert_eq!(refused_at(body, "auth.json"), "versions[0].native[0]");
}

/// Point 4: a native row that names one file a key-file glob covers is refused: a `*` in a key
/// file stands for any name, the empty one included.
#[test]
fn a_native_row_naming_a_file_a_key_glob_covers_is_refused() {
    for (body, value) in [
        (
            "secret_files = [\"{home}/keys/*.json\"]\n\
             native = [{ name = \"a\", root = \"{home}/keys\", pattern = \"token.json\" }]",
            "token.json",
        ),
        (
            "secret_files = [\"{home}/auth*.json\"]\n\
             native = [{ name = \"a\", root = \"{home}\", pattern = \"auth.json\" }]",
            "auth.json",
        ),
    ] {
        assert_eq!(refused_at(body, value), "native[0]", "{body}");
    }
}

/// goalcup fills only `{home}` and `{workspace}`: any other template, in any value it fills, is
/// refused at load rather than handed to the harness as written.
#[test]
fn an_unknown_template_is_refused() {
    for (body, key) in [
        ("env = { X = \"{project}/x\" }", "env.X"),
        ("env = { X = '{\"dir\":\"{project}\"}' }", "env.X"),
        ("home = { X = \"{project}/x\" }", "home.X"),
        ("args = [\"{project}\"]", "args[0]"),
        ("args = [\"--dir={project}/x\"]", "args[0]"),
        ("skills_dir = \"{project}/skills\"", "skills_dir"),
        (
            "[[versions]]\nmatch = \"1.x\"\nenv = { X = \"{project}\" }",
            "versions[0].env.X",
        ),
    ] {
        assert_eq!(refused_at(body, "{project}"), key, "{body}");
    }
}

/// A brace that is no template is the harness's own text, passed as written: an inline-JSON
/// switch loads, so a harness that takes one stays data (point 7).
#[test]
fn an_env_value_with_braces_and_no_template_loads() {
    let body = r#"env = { X_CONFIG = '{"autoupdate":false}', X_RULES = '{"*":"allow"}' }"#;
    load_text(&format!("{HEAD}{body}\n")).unwrap();
}

/// A flag glued to its path, such as `--dir={workspace}/x`, loads: many CLIs take that form.
#[test]
fn a_flag_glued_to_a_template_path_loads() {
    for body in [
        "args = [\"--dir={workspace}/x\"]",
        "resume = [\"-C{workspace}\"]",
        "env = { X = \"--config={home}/c.json\" }",
    ] {
        load_text(&format!("{HEAD}{body}\n")).unwrap_or_else(|e| panic!("{body}: {e}"));
    }
}

/// A filled value that is a path stays under `{home}` or `{workspace}`: an `env` value or an
/// argument cannot point the harness at the participant's real folders.
#[test]
fn a_filled_path_outside_home_or_workspace_is_refused() {
    for (body, key, value) in [
        ("env = { X = \"{home}/../../.codex\" }", "env.X", "/../"),
        ("env = { X = \"/etc{workspace}\" }", "env.X", "/etc"),
        ("args = [\"--dir=/etc{workspace}\"]", "args[0]", "/etc"),
        ("args = [\"-C\", \"{workspace}/..\"]", "args[1]", "/.."),
        (
            "resume = [\"--dir={workspace}/../x\"]",
            "resume[0]",
            "/../x",
        ),
    ] {
        assert_eq!(refused_at(body, value), key, "{body}");
    }
}

/// A variable goalcup sets at every launch stays goalcup's: a connector's own value would be
/// overwritten or dropped without a word.
#[test]
fn a_launch_variable_goalcup_sets_is_refused() {
    for (body, key, value) in [
        (
            "env = { TMUX_TMPDIR = \"/tmp/t\" }",
            "env.TMUX_TMPDIR",
            "/tmp/t",
        ),
        (
            "home = { TMUX_TMPDIR = \"{home}/t\" }",
            "home.TMUX_TMPDIR",
            "{home}/t",
        ),
        ("ca_env = [\"TMUX_TMPDIR\"]", "ca_env[0]", "TMUX_TMPDIR"),
        (
            "env = { GOALCUP_TIME_LEFT_FILE = \"/tmp/t\" }",
            "env.GOALCUP_TIME_LEFT_FILE",
            "/tmp/t",
        ),
        (
            "env = { SSL_CERT_FILE = \"/tmp/t\" }",
            "env.SSL_CERT_FILE",
            "/tmp/t",
        ),
        (
            "[[versions]]\nmatch = \"1.x\"\nenv = { TMUX_TMPDIR = \"/tmp/t\" }",
            "versions[0].env.TMUX_TMPDIR",
            "/tmp/t",
        ),
    ] {
        assert_eq!(refused_at(body, value), key, "{body}");
    }
}

/// A database that holds keys writes `-wal` and `-shm` files beside it with the same keys (point 4),
/// so its `secret_files` entry ends in `*` and no native row can take them.
#[test]
fn every_key_database_entry_covers_its_side_files() {
    for id in file_ids() {
        for f in connector::load(&id, None).unwrap().secret_files {
            assert!(
                !f.ends_with(".db") && !f.ends_with(".sqlite"),
                "{id}: end {f:?} in `*`"
            );
        }
    }
}

/// Screens put the name inside a sentence ("Continuing <name>'s last session."), so it is a plain name.
#[test]
fn every_connector_name_reads_in_a_sentence() {
    for id in file_ids() {
        let name = connector::load(&id, None).unwrap().name;
        assert!(
            !name.contains('('),
            "{id}: name {name:?} must read in \"<name>'s session\""
        );
    }
}
