use crate::ai_handler::AiHandler;
use crate::ai_handler::openai_handler::OpenAiHandler;
use crate::config::AppConfig;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Extra {
    pub name: String,
    pub description: String,
    pub template: String,
    pub env_vars: HashMap<String, String>,
    pub _dir_path: PathBuf,
}

/// Resolve the extras directory:
/// 1. `X_REVIEW_EXTRAS_DIR` env var if set
/// 2. `{cwd}/review-extras/` if it exists
/// 3. None
pub fn resolve_extras_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("X_REVIEW_EXTRAS_DIR") {
        let p = PathBuf::from(&dir);
        let p = if p.is_relative() {
            std::env::current_dir().ok()?.join(dir)
        } else {
            p
        };
        if p.is_dir() {
            return Some(p);
        }
    }
    let cwd = std::env::current_dir().ok()?;
    let default = cwd.join("review-extras");
    if default.is_dir() {
        return Some(default);
    }
    None
}

/// Scan all extras from the extras directory.
pub fn scan_extras(dir: &Path) -> Vec<Extra> {
    let mut extras = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return extras;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };

        // extra.toml is required (contains description + env vars)
        let toml_path = path.join("extra.toml");
        let (description, env_vars) = match parse_extra_toml(&toml_path) {
            Some(d) => d,
            None => continue,
        };

        // pr_review_extra.hbs is required
        let tmpl_path = path.join("pr_review_extra.hbs");
        let template = match std::fs::read_to_string(&tmpl_path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        extras.push(Extra {
            name,
            description,
            template,
            env_vars,
            _dir_path: path,
        });
    }
    extras
}

fn parse_extra_toml(path: &Path) -> Option<(String, HashMap<String, String>)> {
    let content = std::fs::read_to_string(path).ok()?;
    let value = content.parse::<toml::Value>().ok()?;

    let description = value["description"].as_str()?.to_string();

    let mut env_vars = HashMap::new();
    if let Some(table) = value.get("env").and_then(|v| v.as_table()) {
        for (k, v) in table {
            if let Some(s) = v.as_str() {
                env_vars.insert(k.clone(), s.to_string());
            }
        }
    }

    Some((description, env_vars))
}

/// PR metadata for the matching call (no diff — lightweight).
pub struct PrMetadata {
    pub title: String,
    pub description: String,
    pub languages: Vec<String>,
    pub changed_file_list: Vec<String>,
    pub repo_full_name: String,
    pub branch: String,
}

/// Use a flash/lightweight AI model to match extras against PR metadata.
/// Returns a list of matched extra names. Gracefully degrades on failure.
pub async fn match_extras(
    metadata: &PrMetadata,
    extras: &[Extra],
    config: &AppConfig,
) -> Vec<String> {
    if extras.is_empty() {
        return vec![];
    }

    // Resolve flash model config with fallback to main AI config
    let model = config.flash_ai.model.as_deref().unwrap_or(&config.ai.model);
    let api_key = config
        .flash_ai
        .api_key
        .as_deref()
        .or(config.ai.api_key.as_deref());
    let base_url = config
        .flash_ai
        .base_url
        .as_deref()
        .or(config.ai.base_url.as_deref());

    let api_key = match api_key {
        Some(k) => k.to_string(),
        None => {
            eprintln!("  警告：flash 模型 API key 未配置，跳过 extras 匹配");
            return vec![];
        }
    };

    let base_url = base_url
        .unwrap_or("https://api.openai.com/v1")
        .trim_end_matches('/')
        .to_string();

    let flash_config = crate::config::AiConfig {
        model: model.to_string(),
        fallback_models: vec![],
        temperature: 0.0,
        max_tokens: 200,
        base_url: Some(base_url),
        api_key: Some(api_key),
    };

    let handler = match OpenAiHandler::new(&flash_config) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("  警告：flash 模型初始化失败: {e}，跳过 extras 匹配");
            return vec![];
        }
    };

    // Build the matching prompt
    let extras_descriptions: Vec<String> = extras
        .iter()
        .map(|e| {
            format!(
                "- \"{}\": {}",
                e.name,
                e.description.lines().take(5).collect::<Vec<_>>().join(" ")
            )
        })
        .collect();

    let files_summary = metadata
        .changed_file_list
        .iter()
        .take(30)
        .map(|f| format!("  - {f}"))
        .collect::<Vec<_>>()
        .join("\n");

    let system = "你是一个 PR 分类系统。根据 PR 的元数据，判断哪些 review extras 与该 PR 相关。只返回一个 JSON 数组，包含匹配的 extra 名称。不要返回其他内容。";

    let user = format!(
        "可用的 extras:\n{}\n\n\
         PR 元数据:\n\
         标题: {}\n\
         仓库: {}\n\
         分支: {}\n\
         语言: {}\n\
         描述: {}\n\
         变更文件:\n{}\n\n\
         返回匹配的 extra 名称 JSON 数组，例如 [\"linux-kernel-rust\"]",
        extras_descriptions.join("\n"),
        metadata.title,
        metadata.repo_full_name,
        metadata.branch,
        metadata.languages.join(", "),
        metadata.description.chars().take(500).collect::<String>(),
        files_summary,
    );

    eprintln!("  使用 flash 模型 ({model}) 匹配 extras...");

    #[allow(clippy::needless_borrow)]
    match handler.complete(&system, &user).await {
        Ok(response) => {
            let matched = parse_extra_names(&response);
            if !matched.is_empty() {
                eprintln!("  匹配的 extras: {:?}", matched);
            } else {
                eprintln!("  未匹配到任何 extra");
            }
            matched
        }
        Err(e) => {
            eprintln!("  警告：flash 模型调用失败: {e}，跳过 extras 匹配");
            vec![]
        }
    }
}

/// Parse extra names from the flash model response.
fn parse_extra_names(response: &str) -> Vec<String> {
    // Try to find a JSON array in the response
    let text = response.trim();

    // Direct parse attempt
    if let Ok(arr) = serde_json::from_str::<Vec<String>>(text) {
        return arr;
    }

    // Try to extract [... ] from the response
    if let Some(start) = text.find('[')
        && let Some(end) = text[start..].rfind(']')
    {
        let json_str = &text[start..=start + end];
        if let Ok(arr) = serde_json::from_str::<Vec<String>>(json_str) {
            return arr;
        }
    }

    vec![]
}
