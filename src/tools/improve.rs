use crate::ai_handler::AiHandler;
use crate::config::AppConfig;
use crate::error::Result;
use crate::git_provider::GitProvider;
use crate::prompts::PromptManager;
use super::build_prompt_context;

pub async fn run_improve(
    provider: &dyn GitProvider,
    ai: &dyn AiHandler,
    config: &AppConfig,
    prompts: &PromptManager,
) -> Result<String> {
    let ctx = build_prompt_context(provider, config).await?;
    let (system, user) = prompts.improve_prompts(&ctx)?;
    let response = ai.complete(&system, &user).await?;
    Ok(format_improve_response(&response))
}

fn format_improve_response(raw: &str) -> String {
    let yaml_str = extract_yaml(raw);
    match serde_yaml::from_str::<serde_yaml::Value>(yaml_str) {
        Ok(val) => {
            let suggestions = val["suggestions"].as_sequence();
            let mut md = String::from("## Code Improvement Suggestions\n\n");

            if let Some(suggestions) = suggestions {
                for (i, s) in suggestions.iter().enumerate() {
                    let file = s["file"].as_str().unwrap_or("-");
                    let line = s["line"].as_i64().unwrap_or(0);
                    let desc = s["description"].as_str().unwrap_or("");
                    let original = s["original"].as_str().unwrap_or("");
                    let improved = s["improved"].as_str().unwrap_or("");
                    let score = s["score"].as_i64().unwrap_or(0);

                    md.push_str(&format!(
                        "### Suggestion {} (Score: {}/10)\n**{file}:{line}**\n\n{desc}\n\n**Before:**\n```diff\n- {original}\n```\n\n**After:**\n```diff\n+ {improved}\n```\n\n---\n\n",
                        i + 1, score
                    ));
                }
            }

            md
        }
        Err(_) => raw.to_string(),
    }
}

fn extract_yaml(text: &str) -> &str {
    if let Some(start) = text.find("```yaml") {
        let content_start = start + 7;
        if let Some(end) = text[content_start..].find("```") {
            return &text[content_start..content_start + end];
        }
    }
    text
}
