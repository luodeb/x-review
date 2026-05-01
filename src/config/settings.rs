use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    pub ai: AiConfig,
    pub github: GitHubConfig,
    pub gitee: GiteeConfig,
    pub gitea: GiteaConfig,
    pub pr_reviewer: ReviewConfig,
    pub pr_description: DescriptionConfig,
    pub pr_code_suggestions: ImproveConfig,
    pub server: ServerConfig,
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

    #[serde(default)]
    pub require_score_review: bool,

    #[serde(default = "default_true")]
    pub require_tests_review: bool,

    #[serde(default = "default_true")]
    pub persistent_comment: bool,

    #[serde(default = "default_true")]
    pub enable_review_labels_security: bool,

    #[serde(default = "default_true")]
    pub enable_review_labels_effort: bool,
}

#[derive(Debug, Deserialize, Clone)]
pub struct DescriptionConfig {
    #[serde(default)]
    pub publish_labels: bool,

    #[serde(default)]
    pub generate_ai_title: bool,

    #[serde(default = "default_true")]
    pub enable_semantic_files_types: bool,

    #[serde(default = "default_collapsible")]
    pub collapsible_file_list: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ImproveConfig {
    #[serde(default = "default_suggestions_per_chunk")]
    pub num_code_suggestions_per_chunk: u32,

    #[serde(default = "default_true")]
    pub parallel_calls: bool,

    #[serde(default)]
    pub suggestions_score_threshold: i32,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ServerConfig {
    #[serde(default = "default_transport")]
    pub transport: String,

    #[serde(default = "default_host")]
    pub host: String,

    #[serde(default = "default_port")]
    pub port: u16,
}

fn default_model() -> String {
    "gpt-4o".into()
}
fn default_temperature() -> f32 {
    0.2
}
fn default_max_tokens() -> u32 {
    4096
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
fn default_true() -> bool {
    true
}
fn default_collapsible() -> String {
    "adaptive".into()
}
fn default_suggestions_per_chunk() -> u32 {
    3
}
fn default_transport() -> String {
    "stdio".into()
}
fn default_host() -> String {
    "127.0.0.1".into()
}
fn default_port() -> u16 {
    8000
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
                require_score_review: false,
                require_tests_review: true,
                persistent_comment: true,
                enable_review_labels_security: true,
                enable_review_labels_effort: true,
            },
            pr_description: DescriptionConfig {
                publish_labels: false,
                generate_ai_title: false,
                enable_semantic_files_types: true,
                collapsible_file_list: default_collapsible(),
            },
            pr_code_suggestions: ImproveConfig {
                num_code_suggestions_per_chunk: default_suggestions_per_chunk(),
                parallel_calls: true,
                suggestions_score_threshold: 0,
            },
            server: ServerConfig {
                transport: default_transport(),
                host: default_host(),
                port: default_port(),
            },
        }
    }
}
