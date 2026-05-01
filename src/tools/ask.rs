use crate::ai_handler::AiHandler;
use crate::config::AppConfig;
use crate::error::Result;
use crate::git_provider::GitProvider;
use crate::prompts::PromptManager;
use super::build_prompt_context;

pub async fn run_ask(
    provider: &dyn GitProvider,
    ai: &dyn AiHandler,
    config: &AppConfig,
    prompts: &PromptManager,
    question: &str,
) -> Result<String> {
    let mut ctx = build_prompt_context(provider, config).await?;
    ctx.question = question.to_string();
    let (system, user) = prompts.ask_prompts(&ctx)?;
    let response = ai.complete(&system, &user).await?;
    Ok(response)
}
