use thiserror::Error;

#[derive(Error, Debug)]
pub enum XReviewError {
    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Git provider error: {0}")]
    GitProvider(String),

    #[error("AI handler error: {0}")]
    AiHandler(String),

    #[error("PR URL parse error: {0}")]
    UrlParse(String),

    #[error("API error: {0}")]
    Api(String),

    #[error("Token limit exceeded: required {required}, max {max}")]
    TokenLimit { required: usize, max: usize },

    #[error("Template error: {0}")]
    Template(String),
}

pub type Result<T> = std::result::Result<T, XReviewError>;
