//! The connector schema (PRD-11 section 2) and the loader's checks, which are that section's
//! rules and nothing else.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{ConnectorError, ConnectorSource, Form, HostList, launch};

/// One connector file. PRD-10 reads its participant-facing fields directly. `id`, `name` and
/// `program` are required; every other key is optional.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Connector {
    pub id: String,
    pub name: String,
    pub program: String,
    /// Built-in ids this connector had before: `load` and `continue` take them as this one.
    pub old_ids: Vec<String>,
    /// The build these values were checked on; `version::parse` of it is itself.
    pub checked: Option<String>,
    /// Per-version overrides: the first row whose `match` holds for the read version applies.
    pub versions: Vec<VersionRow>,
    pub args: Vec<String>,
    pub resume: Vec<String>,
    /// Variables pointed into the isolated home. Template `{home}`.
    pub home: BTreeMap<String, String>,
    pub env: BTreeMap<String, String>,
    pub ca_env: Vec<String>,
    pub unset: Vec<String>,
    pub refuse_if_set: Vec<RefuseRow>,
    pub host_hints: Vec<HintRow>,
    pub hint_env: Vec<String>,
    pub secret_files: Vec<String>,
    /// Arguments without the program; the watchdog runs `program` followed by them.
    pub before: Vec<Vec<String>>,
    /// Arguments without the program, as in `before`.
    pub after: Vec<Vec<String>>,
    pub native: Vec<NativeRow>,
    pub mask: Vec<MaskRule>,
    pub first_screen: Option<String>,
    /// One plain line the end screen shows for this harness, for example how its subagents are
    /// shown.
    pub end_note: Option<String>,
    pub no_prompts: Vec<SettingRow>,
    /// Launch arguments `start` and `continue` append after `args` and `resume` when setup's
    /// no-prompts answer was yes.
    pub no_prompts_args: Vec<String>,
    pub update_off: Vec<SettingRow>,
    pub skills_dir: Option<String>,
    /// Read by goalcup-verify only (docs/CONNECTOR-SCHEMA.md#the-usage-table); the recorder never
    /// reads it.
    pub usage: toml::Table,

    /// Trust written into the isolated home at every start and continue, never by setup: each
    /// address the harness uses gets the run bundle.
    pub ca_settings: Option<CaSettings>,

    /// Built in or a file. Set by `load`.
    #[serde(skip)]
    pub source: ConnectorSource,
    /// SHA-256 of the exact TOML bytes, 64 hex.
    #[serde(skip)]
    pub sha256: String,
    /// The shared host list in force (the built-in list or a `--hosts` file).
    #[serde(skip)]
    pub hosts: HostList,
}

/// One `[[versions]]` row: the keys a harness release may change, over the base connector. The
/// fixed keys (id, program, home, CA, mask, refusals, usage) are not here, so serde refuses them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionRow {
    /// A `version::matches` spec.
    #[serde(rename = "match")]
    pub spec: String,
    /// Said to the participant at start, and recorded as a `version_note` note.
    pub say: Option<String>,
    pub args: Option<Vec<String>>,
    pub resume: Option<Vec<String>>,
    /// Merged into the base `env` key by key.
    pub env: Option<BTreeMap<String, String>>,
    pub unset: Option<Vec<String>>,
    pub host_hints: Option<Vec<HintRow>>,
    pub secret_files: Option<Vec<String>>,
    pub no_prompts: Option<Vec<SettingRow>>,
    pub no_prompts_args: Option<Vec<String>>,
    pub update_off: Option<Vec<SettingRow>>,
    pub native: Option<Vec<NativeRow>>,
    /// `""` clears the base line.
    pub first_screen: Option<String>,
    pub before: Option<Vec<Vec<String>>>,
    pub after: Option<Vec<Vec<String>>>,
}

/// `dst` replaced by `src` when the row sets it.
fn over<T: Clone>(dst: &mut T, src: &Option<T>) {
    if let Some(v) = src {
        dst.clone_from(v);
    }
}

impl Connector {
    /// The connector with row `i` laid over the base.
    fn apply(&self, i: usize) -> Connector {
        let mut c = self.clone();
        let r = &self.versions[i];
        over(&mut c.args, &r.args);
        over(&mut c.resume, &r.resume);
        // `unset` only adds: a row never lets back a variable the base removes.
        for name in r.unset.iter().flatten() {
            if !c.unset.contains(name) {
                c.unset.push(name.clone());
            }
        }
        over(&mut c.host_hints, &r.host_hints);
        over(&mut c.secret_files, &r.secret_files);
        over(&mut c.no_prompts, &r.no_prompts);
        over(&mut c.no_prompts_args, &r.no_prompts_args);
        over(&mut c.update_off, &r.update_off);
        over(&mut c.native, &r.native);
        over(&mut c.before, &r.before);
        over(&mut c.after, &r.after);
        if let Some(env) = &r.env {
            c.env.extend(env.clone());
        }
        if let Some(line) = &r.first_screen {
            c.first_screen = (!line.is_empty()).then(|| line.clone());
        }
        c
    }

    /// Whose rules an unread version gets, said only on a connector with rows: `checked`, else
    /// the newest version it knows.
    pub fn unread_rules(&self) -> Option<String> {
        (!self.versions.is_empty()).then(|| match &self.checked {
            Some(v) => format!("{} {v}", self.name),
            None => format!("the newest version of {} it knows", self.name),
        })
    }

    /// The connector in force for version `v` and the `match` of the row applied: the first row
    /// that holds, else the base. An unread version gets the base.
    pub fn for_version(
        &self,
        v: Option<&super::version::HarnessVersion>,
    ) -> (Connector, Option<String>) {
        let hit = v
            .and_then(|v| (self.versions.iter()).position(|r| super::version::matches(v, &r.spec)));
        match hit {
            Some(i) => (self.apply(i), Some(self.versions[i].spec.clone())),
            None => (self.clone(), None),
        }
    }
}

/// Where a harness reads trust per model address: entries keyed by an address, each with a CA
/// key (docs/CONNECTOR-SCHEMA.md). Each address the harness uses gets `value` at `key`: on the
/// participant's entry that holds it, else on a new `goalcup-trust-*` entry made from `add`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaSettings {
    /// The config file, under `{home}`.
    pub file: String,
    /// The address keys of the participant's entries, dotted, one `*` for the entry.
    pub entries: Vec<String>,
    /// Keys holding another address the harness calls.
    pub uses: Vec<String>,
    /// The address key of a new entry; its `*` becomes `goalcup-trust-<address>`.
    pub add: String,
    /// The CA key, beside the address key.
    pub key: String,
    /// The CA value, never an address.
    pub value: String,
    /// The addresses given the run bundle when the file names none: `https`, shared-list hosts.
    pub fallback: Vec<String>,
}

/// Before launch, a non-empty value at any of `keys` in `file` refuses the start.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefuseRow {
    pub file: String,
    pub keys: Vec<String>,
}

/// A config file key whose URL value adds a host to the `config` list.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HintRow {
    pub file: String,
    pub key: String,
}

/// A setting written into the isolated home (`no_prompts`, `update_off`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingRow {
    pub file: String,
    pub key: String,
    pub value: String,
}

/// One session-file row as written in the connector.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeRow {
    pub name: String,
    pub root: String,
    pub pattern: String,
    #[serde(default)]
    pub form: Form,
    #[serde(default = "yes")]
    pub warn_missing: bool,
}

fn yes() -> bool {
    true
}

/// A connector mask rule in PRD-05's grammar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawMaskRule", into = "RawMaskRule")]
pub struct MaskRule {
    /// `^[a-z][a-z0-9_]{0,47}$`: what every marker of this rule names.
    pub kind: String,
    pub pattern: MaskPattern,
}

/// The two rule forms. `object` values are refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaskPattern {
    /// `"field": value`, field `[A-Za-z0-9_-]{1,64}`.
    JsonField { field: String, value: FieldValue },
    /// `prefix[a-z0-9-]+: value`, prefix `[a-z][a-z0-9-]{0,63}`.
    HeaderPrefix(String),
}

/// The value half of a JSON field rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldValue {
    /// A non-empty string without escapes.
    String,
    /// A string without escapes, else a bare token (a number).
    Scalar,
}

/// A mask row as written in TOML or JSON, before it is checked.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMaskRule {
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    json_field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<FieldValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    header_prefix: Option<String>,
}

impl TryFrom<RawMaskRule> for MaskRule {
    type Error = &'static str;

    fn try_from(raw: RawMaskRule) -> Result<MaskRule, &'static str> {
        let mut k = raw.kind.bytes();
        let kind_ok = raw.kind.len() <= 48
            && k.next().is_some_and(|b| b.is_ascii_lowercase())
            && k.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !kind_ok {
            return Err("mask: kind must match ^[a-z][a-z0-9_]{0,47}$");
        }
        let pattern = match (raw.json_field, raw.value, raw.header_prefix) {
            (Some(field), Some(value), None) => {
                let ok = (1..=64).contains(&field.len())
                    && field
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
                if !ok {
                    return Err("mask: json_field must match ^[A-Za-z0-9_-]{1,64}$");
                }
                MaskPattern::JsonField { field, value }
            }
            (None, None, Some(prefix)) => {
                let ok = prefix.len() <= 64
                    && prefix
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_lowercase)
                    && prefix
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
                if !ok {
                    return Err("mask: header_prefix must match ^[a-z][a-z0-9-]{0,63}$");
                }
                MaskPattern::HeaderPrefix(prefix)
            }
            _ => {
                return Err(
                    "mask: a rule has json_field with value (string or scalar), or header_prefix",
                );
            }
        };
        Ok(MaskRule {
            kind: raw.kind,
            pattern,
        })
    }
}

impl From<MaskRule> for RawMaskRule {
    fn from(rule: MaskRule) -> RawMaskRule {
        let (json_field, value, header_prefix) = match rule.pattern {
            MaskPattern::JsonField { field, value } => (Some(field), Some(value), None),
            MaskPattern::HeaderPrefix(prefix) => (None, None, Some(prefix)),
        };
        RawMaskRule {
            kind: rule.kind,
            json_field,
            value,
            header_prefix,
        }
    }
}

/// Parses and checks one connector file. `file` names it in errors.
pub fn parse(bytes: &[u8], file: &str) -> Result<Connector, ConnectorError> {
    let mut connector: Connector = from_toml(bytes, file)?;
    check(&connector, file)?;
    check_versions(&connector, file)?;
    connector.sha256 = hex::encode(Sha256::digest(bytes));
    Ok(connector)
}

/// TOML bytes into `T`; an error names the line and never quotes a value.
pub(crate) fn from_toml<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    file: &str,
) -> Result<T, ConnectorError> {
    let parse_error = |line, message| ConnectorError::Parse {
        file: file.to_string(),
        line,
        message,
    };
    let text = std::str::from_utf8(bytes).map_err(|_| parse_error(0, "not UTF-8".into()))?;
    toml::from_str(text).map_err(|e| {
        let line = e
            .span()
            .and_then(|s| text.get(..s.start))
            .map_or(0, |before| before.matches('\n').count() + 1);
        parse_error(line, safe_message(e.message()))
    })
}

/// The parser's message without any value it quoted: serde writes a string value in double
/// quotes, and other values after "invalid type", "invalid value" or "unknown variant", so those
/// keep only their prefix words.
fn safe_message(message: &str) -> String {
    let first = message.lines().next().unwrap_or("");
    let words = [
        "invalid type",
        "invalid value",
        "invalid length",
        "unknown variant",
    ];
    if let Some(what) = words.iter().find(|w| first.starts_with(**w)) {
        return what.to_string();
    }
    match first.find('"') {
        Some(i) => first[..i].trim_end().to_string(),
        None => first.to_string(),
    }
}

/// Whether the code owns `name` (PRD-11 section 3): it removes every `launch::REMOVED` name, sets
/// the proxy and CA variables, `NODE_USE_ENV_PROXY` and `GIT_TERMINAL_PROMPT`, and at each start
/// the `SET_AT_START` ones, never sets the variables that turn TLS checks off, and leaves `HOME`
/// to `home`. No `env` or `ca_env` entry names one; a `home` key names only `HOME`.
fn code_owned(name: &str) -> bool {
    launch::REMOVED.contains(&name)
        || crate::cli::start::SET_AT_START.contains(&name)
        || [
            "NODE_USE_ENV_PROXY",
            "GIT_TERMINAL_PROMPT",
            "HOME",
            "SSL_CERT_DIR",
            "CURL_CA_BUNDLE",
            "NODE_TLS_REJECT_UNAUTHORIZED",
        ]
        .contains(&name)
}

/// The two roots a connector path starts with.
const ROOTS: [&str; 2] = ["{home}", "{workspace}"];

/// Variable name parts that point a harness at a model address.
const MODEL_ADDRESS: &[&str] = &["BASE_URL", "API_BASE", "ENDPOINT", "_HOST", "PROXY"];

/// The loader rules of PRD-11 section 2. `file` names the connector in errors.
fn check(c: &Connector, file: &str) -> Result<(), ConnectorError> {
    let invalid = |key: String, reason| ConnectorError::Invalid {
        file: file.to_string(),
        key,
        reason,
    };
    let address = |key| ConnectorError::ModelAddress {
        file: file.to_string(),
        key,
    };
    let id_ok = (1..=32).contains(&c.id.len())
        && c.id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !id_ok {
        return Err(invalid("id".into(), "must match [a-z0-9-]{1,32}"));
    }
    if c.name.is_empty() || c.program.is_empty() {
        return Err(invalid("name, program".into(), "both are required"));
    }

    // No model address in connector data.
    for (name, value) in &c.env {
        let upper = name.to_ascii_uppercase();
        if MODEL_ADDRESS.iter().any(|p| upper.contains(p)) || value.contains("://") {
            return Err(address(format!("env.{name}")));
        }
    }
    // Paths and how many `ROOTS` each may use: what is written goes into the isolated home only.
    let mut files: Vec<(String, &str, usize)> = Vec::new();
    for (list, rows) in [("no_prompts", &c.no_prompts), ("update_off", &c.update_off)] {
        for (i, row) in rows.iter().enumerate() {
            if row.value.contains("://") {
                return Err(address(format!("{list}[{i}].value")));
            }
            files.push((format!("{list}[{i}].file"), &row.file, 1));
        }
    }

    if let Some(t) = &c.ca_settings {
        if t.value.contains("://") {
            return Err(address("ca_settings.value".into()));
        }
        // `a.*.url`: one `*` part for the entry, then the address key.
        let shape = |k: &String| {
            let parts: Vec<&str> = k.split('.').collect();
            parts.iter().filter(|p| **p == "*").count() == 1 && parts.last() != Some(&"*")
        };
        if !t.entries.iter().chain([&t.add]).all(shape) || t.key.contains(['.', '*']) {
            return Err(invalid(
                "ca_settings".into(),
                "entries and add hold one `*` part each, not the last; key is one plain part",
            ));
        }
        files.push(("ca_settings.file".into(), &t.file, 1));
    }

    // Variables the code sets stay the code's.
    for name in c.env.keys() {
        if code_owned(name)
            || c.home.contains_key(name)
            || c.ca_env.contains(name)
            || c.unset.contains(name)
        {
            return Err(invalid(
                format!("env.{name}"),
                "the code sets this variable; use home, ca_env or unset",
            ));
        }
    }
    for (i, name) in c.ca_env.iter().enumerate() {
        if code_owned(name) || c.home.contains_key(name) {
            return Err(invalid(
                format!("ca_env[{i}]"),
                "the code sets this variable; ca_env names the harness's own CA variable",
            ));
        }
    }
    for name in c.home.keys() {
        if name != "HOME" && code_owned(name) {
            return Err(invalid(
                format!("home.{name}"),
                "the code sets this variable; home names the harness's own folder variables",
            ));
        }
    }

    // Every path stays under the isolated home or the workspace.
    for (name, value) in &c.env {
        if !filled_ok(value, &ROOTS) {
            return Err(invalid(
                format!("env.{name}"),
                "the only templates are {home} and {workspace}; a value with one is a path from \
                 it, after at most a prefix with no `/` such as `--dir=`, with no `.`, `..` or \
                 empty component",
            ));
        }
    }
    for (name, value) in &c.home {
        if under(value, &["{home}"]).is_none() {
            return Err(invalid(
                format!("home.{name}"),
                "must start with {home}, with no `.`, `..` or empty component",
            ));
        }
    }
    for (list, args) in [
        ("args", &c.args),
        ("resume", &c.resume),
        ("no_prompts_args", &c.no_prompts_args),
    ] {
        for (i, arg) in args.iter().enumerate() {
            if arg.contains("://") {
                return Err(address(format!("{list}[{i}]")));
            }
            if !filled_ok(arg, &["{workspace}"]) {
                return Err(invalid(
                    format!("{list}[{i}]"),
                    "the only template here is {workspace}; an argument with it is a path from it, \
                     after at most a prefix with no `/` such as `--dir=`, with no `.`, `..` or \
                     empty component",
                ));
            }
        }
    }
    if let Some(dir) = &c.skills_dir {
        files.push(("skills_dir".into(), dir, 1));
    }
    for (i, row) in c.refuse_if_set.iter().enumerate() {
        files.push((format!("refuse_if_set[{i}].file"), &row.file, 2));
    }
    for (i, row) in c.host_hints.iter().enumerate() {
        files.push((format!("host_hints[{i}].file"), &row.file, 2));
    }
    for (i, file) in c.secret_files.iter().enumerate() {
        files.push((format!("secret_files[{i}]"), file, 2));
    }
    for (key, path, roots) in files {
        let star_early = under(path, &ROOTS[..roots]).map(|rest| {
            let parts: Vec<&str> = rest.split('/').collect();
            parts[..parts.len() - 1].iter().any(|p| p.contains('*'))
        });
        if star_early != Some(false) {
            return Err(invalid(
                key,
                "must start with {home}, or {workspace} for a file only read, with no `.`, `..` \
                 or empty component, no other template, and a `*` only in the last component",
            ));
        }
    }

    let mut names = BTreeSet::new();
    for (i, row) in c.native.iter().enumerate() {
        if !names.insert(row.name.as_str()) {
            return Err(invalid(
                format!("native[{i}].name"),
                "native row names are unique within a connector",
            ));
        }
        if under(&row.root, &ROOTS).is_none() {
            return Err(invalid(
                format!("native[{i}].root"),
                "must start with {home} or {workspace}, with no `.`, `..` or empty component",
            ));
        }
        let pattern = crate::native::pattern::parse(&row.pattern)
            .map_err(|e| invalid(format!("native[{i}].pattern"), e.0))?;
        // Point 4: no row reads a key file; a `*` in a key file stands for any name.
        let reads = |file: &String| {
            let rest = file
                .strip_prefix(&row.root)
                .and_then(|r| r.strip_prefix('/'));
            rest.is_some_and(|rest| {
                let (dir, name) = rest.rsplit_once('/').unwrap_or(("", rest));
                pattern.may_take(std::path::Path::new(dir), name)
            })
        };
        if c.secret_files.iter().any(reads) {
            return Err(invalid(
                format!("native[{i}]"),
                "reads a file secret_files names; a native row never reads a key file",
            ));
        }
    }
    Ok(())
}

/// `checked` is a version word as `version::parse` reads it, and every row, laid over the base,
/// passes the base's checks; an error key starts `versions[<i>].`.
fn check_versions(c: &Connector, file: &str) -> Result<(), ConnectorError> {
    if let Some(checked) = &c.checked
        && super::version::parse(checked).is_none_or(|v| &v.text != checked)
    {
        return Err(ConnectorError::Invalid {
            file: file.to_string(),
            key: "checked".into(),
            reason: "must be a version such as 2.2.2",
        });
    }
    // An unread version gets the base and is told it got `checked`'s rules: so no row may hold it.
    let checked = c.checked.as_deref().and_then(super::version::parse);
    if checked.is_some() && c.for_version(checked.as_ref()).1.is_some() {
        return Err(ConnectorError::Invalid {
            file: file.to_string(),
            key: "checked".into(),
            reason: "a [[versions]] row holds for it; checked names the base's build",
        });
    }
    for i in 0..c.versions.len() {
        let prefix = |key: String| format!("versions[{i}].{key}");
        if !super::version::spec_ok(&c.versions[i].spec) {
            return Err(ConnectorError::Invalid {
                file: file.to_string(),
                key: prefix("match".into()),
                reason: "must be a version spec such as 1.x, 0.22.6 or >=1.2,<2",
            });
        }
        check(&c.apply(i), file).map_err(|e| match e {
            ConnectorError::Invalid { file, key, reason } => ConnectorError::Invalid {
                file,
                key: prefix(key),
                reason,
            },
            ConnectorError::ModelAddress { file, key } => ConnectorError::ModelAddress {
                file,
                key: prefix(key),
            },
            other => other,
        })?;
    }
    Ok(())
}

/// The path after a leading root template from `roots`, when it stays under that root: each
/// component after it is not empty, `.` or `..`, and holds no brace or NUL.
fn under<'a>(path: &'a str, roots: &[&str]) -> Option<&'a str> {
    let rest = roots.iter().find_map(|root| path.strip_prefix(root))?;
    let clean = |part: &str| {
        !part.is_empty() && part != "." && part != ".." && !part.contains(['{', '}', '\0'])
    };
    let stays = rest.is_empty()
        || rest
            .strip_prefix('/')
            .is_some_and(|r| r.split('/').all(clean));
    stays.then_some(rest)
}

/// A value `launch::fill` fills holds no `{word}` template but `roots`, and from the first of them
/// on is a path that stays under it (`under`), after a prefix with no `/`, such as `--dir=`. Other
/// braces, as in inline JSON, reach the harness as written.
fn filled_ok(s: &str, roots: &[&str]) -> bool {
    let word = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    let unknown = s
        .split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}'))
        .any(|(w, _)| word(w) && !roots.contains(&format!("{{{w}}}").as_str()));
    let first = roots.iter().filter_map(|root| s.find(root)).min();
    !unknown && first.is_none_or(|i| !s[..i].contains('/') && under(&s[i..], roots).is_some())
}
