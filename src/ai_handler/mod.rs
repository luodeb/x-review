pub mod openai_handler;

use crate::error::Result;
use async_trait::async_trait;
use serde_json::Value;

/// A function that executes a tool call and returns the result.
pub type ToolFn = Box<dyn Fn(&str, &str) -> String + Send + Sync>;

/// Tool definition for AI completion with tools.
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub parameters: Value,
    pub execute: ToolFn,
}

#[async_trait]
pub trait AiHandler: Send + Sync {
    async fn complete(&self, system: &str, user: &str) -> Result<String>;

    /// Complete with tool support. The AI can call tools during generation;
    /// each tool call is executed and the result is fed back until the AI
    /// returns a final text response.
    async fn complete_with_tools(
        &self,
        system: &str,
        user: &str,
        tools: Vec<ToolDef>,
    ) -> Result<String>;
}
