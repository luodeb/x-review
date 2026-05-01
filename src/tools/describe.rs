use crate::ai_handler::AiHandler;
use crate::config::AppConfig;
use crate::error::Result;
use crate::git_provider::GitProvider;
use crate::prompts::PromptManager;
use super::build_prompt_context;

pub async fn run_describe(
    provider: &dyn GitProvider,
    ai: &dyn AiHandler,
    config: &AppConfig,
    prompts: &PromptManager,
) -> Result<String> {
    let ctx = build_prompt_context(provider, config).await?;
    let (system, user) = prompts.description_prompts(&ctx)?;
    let response = ai.complete(&system, &user).await?;
    Ok(format_description_response(&response))
}

fn format_description_response(raw: &str) -> String {
    let yaml_str = extract_yaml(raw);
    match serde_yaml::from_str::<serde_yaml::Value>(yaml_str) {
        Ok(val) => {
            let desc = &val["pr_description"];
            let title = desc["title"].as_str().unwrap_or("");
            let summary = desc["summary"].as_str().unwrap_or("");
            let changes = desc["changes"].as_sequence();
            let pr_type = desc["type"].as_str().unwrap_or("");

            let mut md = format!("# {title}\n\n**Type:** {pr_type}\n\n{summary}\n\n## Changes\n\n");
            if let Some(changes) = changes {
                for c in changes {
                    if let Some(s) = c.as_str() {
                        md.push_str(&format!("- {s}\n"));
                    }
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
