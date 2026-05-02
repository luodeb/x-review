pub mod settings;

pub use settings::{AiConfig, AppConfig};

use crate::error::{Result, XReviewError};
use std::path::Path;

impl AppConfig {
    pub fn load(config_path: &Path) -> Result<Self> {
        dotenvy::from_path_override(".env").ok();

        let config = if config_path.exists() {
            let content = std::fs::read_to_string(config_path)
                .map_err(|e| XReviewError::Config(format!("Failed to read config file: {e}")))?;
            let mut config: AppConfig = toml::from_str(&content)
                .map_err(|e| XReviewError::Config(format!("Failed to parse config TOML: {e}")))?;
            config.merge_env_vars();
            config
        } else {
            let mut config = AppConfig::default();
            config.merge_env_vars();
            config
        };

        Ok(config)
    }

    fn merge_env_vars(&mut self) {
        if let Ok(v) = std::env::var("X_REVIEW_AI_API_KEY") {
            self.ai.api_key = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_AI_BASE_URL") {
            self.ai.base_url = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_AI_MODEL") {
            self.ai.model = v;
        }
        if let Ok(v) = std::env::var("X_REVIEW_AI_FLASH_MODEL") {
            self.flash_ai.model = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_AI_FLASH_BASE_URL") {
            self.flash_ai.base_url = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_AI_FLASH_API_KEY") {
            self.flash_ai.api_key = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_GITHUB_TOKEN") {
            self.github.token = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_GITEE_TOKEN") {
            self.gitee.token = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_GITEE_URL") {
            self.gitee.url = v;
        }
        if let Ok(v) = std::env::var("X_REVIEW_GITEA_TOKEN") {
            self.gitea.token = Some(v);
        }
        if let Ok(v) = std::env::var("X_REVIEW_GITEA_URL") {
            self.gitea.url = v;
        }
    }
}
