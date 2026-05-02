use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    pub ai: AiConfig,
    #[serde(default)]
    pub flash_ai: FlashAiConfig,
    pub github: GitHubConfig,
    pub gitee: GiteeConfig,
    pub gitea: GiteaConfig,
    pub pr_reviewer: ReviewConfig,
    pub pr_code_suggestions: ImproveConfig,
}

#[derive(Debug, Deserialize, Clone)]
pub struct AiConfig {
    #[serde(default = "default_model")]
    pub model: String,

    #[serde(default)]
    pub fallback_models: Vec<String>,

    #[serde(default = "default_temperature")]
    pub temperature: f32,

    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,

    /// Loaded from X_REVIEW_AI_BASE_URL env var
    #[serde(default)]
    pub base_url: Option<String>,

    /// Loaded from X_REVIEW_AI_API_KEY env var
    #[serde(default)]
    pub api_key: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct GitHubConfig {
    /// Loaded from X_REVIEW_GITHUB_TOKEN env var
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct GiteeConfig {
    #[serde(default = "default_gitee_url")]
    pub url: String,

    /// Loaded from X_REVIEW_GITEE_TOKEN env var
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct FlashAiConfig {
    #[serde(default)]
    pub model: Option<String>,

    #[serde(default)]
    pub base_url: Option<String>,

    #[serde(default)]
    pub api_key: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct GiteaConfig {
    #[serde(default = "default_gitea_url")]
    pub url: String,

    /// Loaded from X_REVIEW_GITEA_TOKEN env var
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ReviewConfig {
    #[serde(default = "default_num_findings")]
    pub num_max_findings: u32,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ImproveConfig {
    #[serde(default = "default_suggestions_per_chunk")]
    pub num_code_suggestions_per_chunk: u32,
}

fn default_model() -> String {
    "gpt-4o".into()
}
fn default_temperature() -> f32 {
    0.2
}
fn default_max_tokens() -> u32 {
    1000000
}
fn default_gitee_url() -> String {
    "https://gitee.com".into()
}
fn default_gitea_url() -> String {
    "https://gitea.com".into()
}
fn default_num_findings() -> u32 {
    10
}
fn default_suggestions_per_chunk() -> u32 {
    3
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ai: AiConfig {
                model: default_model(),
                fallback_models: vec![],
                temperature: default_temperature(),
                max_tokens: default_max_tokens(),
                base_url: None,
                api_key: None,
            },
            flash_ai: FlashAiConfig {
                model: None,
                base_url: None,
                api_key: None,
            },
            github: GitHubConfig { token: None },
            gitee: GiteeConfig {
                url: default_gitee_url(),
                token: None,
            },
            gitea: GiteaConfig {
                url: default_gitea_url(),
                token: None,
            },
            pr_reviewer: ReviewConfig {
                num_max_findings: default_num_findings(),
            },
            pr_code_suggestions: ImproveConfig {
                num_code_suggestions_per_chunk: default_suggestions_per_chunk(),
            },
        }
    }
}
