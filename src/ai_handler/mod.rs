pub mod openai_handler;

use crate::error::Result;
use async_trait::async_trait;

#[async_trait]
pub trait AiHandler: Send + Sync {
    async fn complete(&self, system: &str, user: &str) -> Result<String>;

    async fn complete_with_model(&self, model: &str, system: &str, user: &str) -> Result<String>;
}
