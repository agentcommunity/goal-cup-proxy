//! Hermes names a provider's base-URL variable in `hint_env`; the provider's default host must be on
//! the shared host list, or a run with no override would pass that provider through unrecorded
//! (point 1). Defaults read in Hermes v0.23.4 (plugins/model-providers/*/__init__.py,
//! hermes_cli/auth.py, hermes_cli/providers.py).

use goalcup::connector::{self, Decision, HostList, builtin};

/// Each `hint_env` variable and the host its provider calls with no override.
const DEFAULT_HOSTS: [(&str, &str); 28] = [
    ("OPENAI_BASE_URL", "api.openai.com"),
    ("OPENROUTER_BASE_URL", "openrouter.ai"),
    ("HERMES_CODEX_BASE_URL", "chatgpt.com"),
    ("ANTHROPIC_BASE_URL", "api.anthropic.com"),
    ("AI_GATEWAY_BASE_URL", "ai-gateway.vercel.sh"),
    (
        "BEDROCK_BASE_URL",
        "bedrock-runtime.us-east-1.amazonaws.com",
    ),
    ("GEMINI_BASE_URL", "generativelanguage.googleapis.com"),
    ("DEEPSEEK_BASE_URL", "api.deepseek.com"),
    ("XAI_BASE_URL", "api.x.ai"),
    ("DASHSCOPE_BASE_URL", "dashscope-intl.aliyuncs.com"),
    (
        "ALIBABA_CODING_PLAN_BASE_URL",
        "coding-intl.dashscope.aliyuncs.com",
    ),
    ("KIMI_BASE_URL", "api.moonshot.ai"),
    ("GLM_BASE_URL", "api.z.ai"),
    ("MINIMAX_BASE_URL", "api.minimax.io"),
    ("MINIMAX_CN_BASE_URL", "api.minimaxi.com"),
    ("STEPFUN_BASE_URL", "api.stepfun.ai"),
    ("ARCEE_BASE_URL", "api.arcee.ai"),
    ("GMI_BASE_URL", "api.gmi-serving.com"),
    ("ACTUAL_BASE_URL", "api.actual.inc"),
    ("NVIDIA_BASE_URL", "integrate.api.nvidia.com"),
    ("OPENCODE_ZEN_BASE_URL", "opencode.ai"),
    ("OPENCODE_GO_BASE_URL", "opencode.ai"),
    ("KILOCODE_BASE_URL", "api.kilo.ai"),
    ("HF_BASE_URL", "router.huggingface.co"),
    ("XIAOMI_BASE_URL", "api.xiaomimimo.com"),
    ("TOKENHUB_BASE_URL", "tokenhub.tencentmaas.com"),
    ("TOKENPLAN_BASE_URL", "api.lkeap.cloud.tencent.com"),
    ("OLLAMA_BASE_URL", "ollama.com"),
];

/// No fixed default host: the address is the participant's own or is computed at run time.
const NO_DEFAULT_HOST: [&str; 4] = [
    "CUSTOM_BASE_URL",        // user-configured endpoint
    "AZURE_FOUNDRY_BASE_URL", // per-resource, given at setup
    "LM_BASE_URL",            // LM Studio, a local server
    "COPILOT_API_BASE_URL",   // Copilot addresses are set at runtime
];
const NO_DEFAULT_HOST_ACP: &str = "COPILOT_ACP_BASE_URL";

#[test]
fn every_hermes_hint_env_provider_default_host_is_recorded() {
    let c = connector::load("hermes-cli", None).unwrap();
    let hosts = HostList::from_file(builtin::HOSTS.as_bytes(), "model-hosts.toml").unwrap();
    for var in &c.hint_env {
        let known = DEFAULT_HOSTS.iter().find(|(v, _)| v == var);
        let skipped = NO_DEFAULT_HOST.contains(&var.as_str()) || var == NO_DEFAULT_HOST_ACP;
        assert!(
            known.is_some() || skipped,
            "{var}: name its default host in DEFAULT_HOSTS or say why it has none"
        );
        if let Some((_, host)) = known {
            assert!(
                matches!(hosts.decide(host), Decision::Listed { .. }),
                "{var}: default host {host} is not on the host list"
            );
        }
    }
}
