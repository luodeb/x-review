use crate::ai_handler::{AiHandler, ToolDef};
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
    let (mut ctx, _pr, matched_extras, _all_extras) =
        super::build_prompt_context_with_cache(provider, config).await?;

    // Annotate diff with line numbers so the AI reports accurate line references
    ctx.diff = git_provider::annotate_diff_lines(&ctx.diff);

    // Render matched extras' review prompts
    ctx.project_review_extra = prompts.render_extras_review_extra(&matched_extras, &ctx)?;

    let (system, user) = prompts.review_prompts(&ctx)?;

    // Build readfile tool for local file access
    let readfile_tool = build_readfile_tool();

    let response = ai
        .complete_with_tools(&system, &user, vec![readfile_tool])
        .await?;

    let yaml_str = extract_yaml(&response);
    let findings = parse_findings(yaml_str);
    let markdown = format_review_markdown(yaml_str, &findings);

    Ok(ReviewResult { markdown, findings })
}

fn build_readfile_tool() -> ToolDef {
    ToolDef {
        name: "readfile".into(),
        description: "读取本地文件内容。path 为绝对路径或相对路径，offset 为起始行号（从1开始），limit 为最多读取行数。".into(),
        parameters: serde_json::json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "要读取的文件路径（绝对路径或相对路径）"
                },
                "offset": {
                    "type": "integer",
                    "description": "起始行号（从1开始），不填则从开头"
                },
                "limit": {
                    "type": "integer",
                    "description": "最多读取的行数，不填则读取全部"
                }
            },
            "required": ["path"]
        }),
        execute: Box::new(|_name, args_json| {
            let args: serde_json::Value = match serde_json::from_str(args_json) {
                Ok(v) => v,
                Err(e) => return format!("Error parsing arguments: {e}"),
            };

            let path_str = match args["path"].as_str() {
                Some(p) => p,
                None => return "Error: missing 'path' parameter".into(),
            };

            let path = if path_str.starts_with('/') {
                std::path::PathBuf::from(path_str)
            } else {
                match std::env::current_dir() {
                    Ok(dir) => dir.join(path_str),
                    Err(e) => return format!("Error resolving path: {e}"),
                }
            };

            if !path.exists() {
                return format!("Error: path not found: {}", path.display());
            }

            if path.is_dir() {
                let mut entries: Vec<_> = match std::fs::read_dir(&path) {
                    Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
                    Err(e) => return format!("Error reading directory: {e}"),
                };
                entries.sort_by_key(|e| e.file_name());
                let items: Vec<String> = entries
                    .iter()
                    .map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        let suffix = if e.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                            "/"
                        } else {
                            ""
                        };
                        format!("{name}{suffix}")
                    })
                    .collect();
                return format!(
                    "Directory: {} ({} items)\n{}",
                    path.display(),
                    items.len(),
                    items.join("\n")
                );
            }

            let content = match std::fs::read_to_string(&path) {
                Ok(c) => c,
                Err(e) => return format!("Error reading file: {e}"),
            };

            let lines: Vec<&str> = content.lines().collect();
            let total = lines.len();

            let offset = args["offset"].as_u64().map(|o| (o as usize).saturating_sub(1));
            let limit = args["limit"].as_u64().map(|l| l as usize);

            let start = offset.unwrap_or(0);
            let end = limit.map(|l| (start + l).min(total)).unwrap_or(total);

            if start >= total {
                return format!("File has {total} lines, offset {} out of range", start + 1);
            }

            let selected: Vec<String> = lines[start..end]
                .iter()
                .enumerate()
                .map(|(i, line)| format!("{:>6}\t{}", start + i + 1, line))
                .collect();

            format!(
                "File: {} (lines {}-{}, total {})\n{}",
                path.display(),
                start + 1,
                end,
                total,
                selected.join("\n")
            )
        }),
    }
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
