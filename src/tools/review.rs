use crate::ai_handler::AiHandler;
use crate::config::AppConfig;
use crate::error::Result;
use crate::git_provider::{self, FileDiff, GitProvider, InlineComment};
use crate::prompts::PromptManager;

pub struct ReviewResult {
    pub markdown: String,
    pub findings: Vec<ReviewFinding>,
}

pub struct ReviewFinding {
    pub finding_type: String,
    pub severity: String,
    pub file: String,
    pub line: Option<u64>,
    pub position: Option<u64>,
    pub title: String,
    pub description: String,
    pub suggestion: String,
}

pub async fn run_review(
    provider: &dyn GitProvider,
    ai: &dyn AiHandler,
    config: &AppConfig,
    prompts: &PromptManager,
) -> Result<ReviewResult> {
    let (mut ctx, pr) = super::build_prompt_context_with_cache(provider, config).await?;

    // Render project-specific review extra prompt based on repo full name
    ctx.project_review_extra =
        prompts.render_project_review_extra(&pr.base_repo_full_name, &ctx)?;

    let (system, user) = prompts.review_prompts(&ctx)?;
    let response = ai.complete(&system, &user).await?;

    let yaml_str = extract_yaml(&response);
    let findings = parse_findings(yaml_str);
    let markdown = format_review_markdown(yaml_str, &findings);

    Ok(ReviewResult { markdown, findings })
}

fn parse_findings(yaml_str: &str) -> Vec<ReviewFinding> {
    let val = match serde_yaml::from_str::<serde_yaml::Value>(yaml_str) {
        Ok(v) => v,
        Err(_) => return vec![],
    };

    let findings_val = match val["review"]["findings"].as_sequence() {
        Some(f) => f,
        None => return vec![],
    };

    findings_val
        .iter()
        .map(|f| {
            let file = f["file"].as_str().unwrap_or("-").to_string();
            let line = f["line"].as_u64();
            let position = f["position"].as_u64();
            ReviewFinding {
                finding_type: f["type"].as_str().unwrap_or("Unknown").to_string(),
                severity: f["severity"].as_str().unwrap_or("Medium").to_string(),
                file,
                line,
                position,
                title: f["title"].as_str().unwrap_or("").to_string(),
                description: f["description"].as_str().unwrap_or("").to_string(),
                suggestion: f["suggestion"].as_str().unwrap_or("").to_string(),
            }
        })
        .collect()
}

fn format_review_markdown(yaml_str: &str, findings: &[ReviewFinding]) -> String {
    let val = match serde_yaml::from_str::<serde_yaml::Value>(yaml_str) {
        Ok(v) => v,
        Err(_) => return yaml_str.to_string(),
    };

    let review = &val["review"];
    let score = review["score"].as_i64().unwrap_or(0);
    let summary = review["summary"].as_str().unwrap_or("No summary");

    let mut md = format!("## 代码审查结果（评分：{}/10）\n\n{summary}\n\n", score);

    for f in findings {
        let loc = match f.line {
            Some(l) => format!("{}:{}", f.file, l),
            None => f.file.clone(),
        };
        md.push_str(&format!(
            "### [{}] {} ({})\n**{}**\n\n{}\n\n{}\n\n---\n\n",
            f.severity, f.title, f.finding_type, loc, f.description, f.suggestion
        ));
    }

    md
}

/// Post review findings as inline comments on the PR
pub async fn post_review_inline(
    provider: &dyn GitProvider,
    result: &ReviewResult,
    diff_files: &[FileDiff],
) -> Result<()> {
    for finding in &result.findings {
        if finding.file == "-" || finding.file.is_empty() {
            continue;
        }

        // Find the diff file to compute position from line number
        let position = finding.position.or_else(|| {
            git_provider::compute_diff_position(diff_files, &finding.file, finding.line)
        });

        let body = format!(
            "**[{}] {}（{}）**\n\n{}\n\n{}",
            finding.severity,
            finding.title,
            finding.finding_type,
            finding.description,
            finding.suggestion
        );

        let comment = InlineComment {
            path: finding.file.clone(),
            line: finding.line.unwrap_or(1),
            position,
            commit_sha: None,
            body,
            side: None,
        };

        match provider.post_inline_comment(comment).await {
            Ok(()) => eprintln!("  Posted inline comment on {}", finding.file),
            Err(e) => eprintln!("  Failed to post inline comment on {}: {e}", finding.file),
        }
    }
    Ok(())
}

fn extract_yaml(text: &str) -> &str {
    if let Some(start) = text.find("```yaml") {
        let content_start = start + 7;
        if let Some(end) = text[content_start..].find("```") {
            return &text[content_start..content_start + end];
        }
    }
    if let Some(start) = text.find("```yml") {
        let content_start = start + 6;
        if let Some(end) = text[content_start..].find("```") {
            return &text[content_start..content_start + end];
        }
    }
    text
}
