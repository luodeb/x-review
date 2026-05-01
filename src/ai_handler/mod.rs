pub mod openai_handler;

use crate::error::Result;
use async_trait::async_trait;

#[async_trait]
pub trait AiHandler: Send + Sync {
    async fn complete(&self, system: &str, user: &str) -> Result<String>;
}
