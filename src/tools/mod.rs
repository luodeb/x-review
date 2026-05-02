pub mod ask;
pub mod describe;
pub mod improve;
pub mod review;

use crate::config::AppConfig;
use crate::error::Result;
use crate::extras::{self, Extra, PrMetadata};
use crate::git_cache::GitCache;
use crate::git_provider::{GitProvider, Platform, PullRequest};
use crate::prompts::{ChangedFileEntry, PromptContext};

pub async fn build_prompt_context(
    provider: &dyn GitProvider,
    config: &AppConfig,
) -> Result<PromptContext> {
    let pr = provider.get_pr().await?;
    let diff = provider.get_pr_diff().await?;
    let languages = provider.get_languages().await.unwrap_or_default();

    Ok(PromptContext {
        title: pr.title,
        branch: format!("{} -> {}", pr.source_branch, pr.target_branch),
        description: pr.body.unwrap_or_default(),
        language: languages.join(", "),
        diff,
        num_findings: config.pr_reviewer.num_max_findings,
        num_suggestions: config.pr_code_suggestions.num_code_suggestions_per_chunk,
        question: String::new(),
        commit_messages: vec![],
        file_types: std::collections::HashMap::new(),
        changed_files_full: vec![],
        cache_path: String::new(),
        changed_file_list: vec![],
        linux_source_path: String::new(),
        project_review_extra: String::new(),
        extras_dir: String::new(),
    })
}

/// Build prompt context with git cache for local file access.
/// Clones/fetches the repo, provides file list and cache path for AI to read on demand.
pub async fn build_prompt_context_with_cache(
    provider: &dyn GitProvider,
    config: &AppConfig,
) -> Result<(PromptContext, PullRequest, Vec<String>, Vec<Extra>)> {
    let pr = provider.get_pr().await?;
    let diff = provider.get_pr_diff().await?;
    let languages = provider.get_languages().await.unwrap_or_default();
    let diff_files = provider.get_diff_files().await?;

    // Build changed file list with stats
    let changed_file_list: Vec<ChangedFileEntry> = diff_files
        .iter()
        .map(|f| ChangedFileEntry {
            path: f.path.clone(),
            status: format!("{:?}", f.status),
            additions: f.additions,
            deletions: f.deletions,
        })
        .collect();

    // Try to use git cache
    let cache = GitCache::new()?;
    let cache_path = match cache
        .prepare(
            &pr,
            provider.platform(),
            &token_for_platform(config, provider.platform()),
        )
        .await
    {
        Ok(repo_dir) => {
            eprintln!("  缓存就绪: {}", repo_dir.display());
            repo_dir.to_string_lossy().to_string()
        }
        Err(e) => {
            eprintln!("  警告：git 缓存准备失败: {e}");
            String::new()
        }
    };

    // Scan and match extras using flash model
    let (matched_names, all_extras) =
        scan_and_match_extras(&pr, &languages, &changed_file_list, config).await;

    // Resolve linux source path from matched extras
    let linux_source_path = resolve_linux_source(&matched_names, &all_extras, &cache).await;

    let extras_dir = extras::resolve_extras_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let ctx = PromptContext {
        title: pr.title.clone(),
        branch: format!("{} -> {}", pr.source_branch, pr.target_branch),
        description: pr.body.clone().unwrap_or_default(),
        language: languages.join(", "),
        diff,
        num_findings: config.pr_reviewer.num_max_findings,
        num_suggestions: config.pr_code_suggestions.num_code_suggestions_per_chunk,
        question: String::new(),
        commit_messages: vec![],
        file_types: std::collections::HashMap::new(),
        changed_files_full: vec![],
        cache_path,
        changed_file_list,
        linux_source_path,
        project_review_extra: String::new(),
        extras_dir,
    };

    Ok((ctx, pr, matched_names, all_extras))
}

/// Scan extras and match using flash model.
async fn scan_and_match_extras(
    pr: &PullRequest,
    languages: &[String],
    changed_file_list: &[ChangedFileEntry],
    config: &AppConfig,
) -> (Vec<String>, Vec<Extra>) {
    let Some(extras_dir) = extras::resolve_extras_dir() else {
        return (vec![], vec![]);
    };

    let all_extras = extras::scan_extras(&extras_dir);
    if all_extras.is_empty() {
        return (vec![], vec![]);
    }

    eprintln!("  发现 {} 个 review extra(s)", all_extras.len());

    let file_paths: Vec<String> = changed_file_list
        .iter()
        .map(|f| {
            if f.additions > 0 || f.deletions > 0 {
                format!(
                    "{} ({}, +{}/-{})",
                    f.path, f.status, f.additions, f.deletions
                )
            } else {
                format!("{} ({})", f.path, f.status)
            }
        })
        .collect();

    let metadata = PrMetadata {
        title: pr.title.clone(),
        description: pr.body.clone().unwrap_or_default(),
        languages: languages.to_vec(),
        changed_file_list: file_paths,
        repo_full_name: pr.base_repo_full_name.clone(),
        branch: format!("{} -> {}", pr.source_branch, pr.target_branch),
    };

    let matched = extras::match_extras(&metadata, &all_extras, config).await;
    (matched, all_extras)
}

/// Resolve LINUX_SOURCE_PATH from matched extras' env files.
async fn resolve_linux_source(
    matched_names: &[String],
    all_extras: &[Extra],
    cache: &GitCache,
) -> String {
    // Find the first matched extra that has LINUX_SOURCE_PATH
    let extra = matched_names.iter().find_map(|name| {
        all_extras
            .iter()
            .find(|e| e.name == *name && e.env_vars.contains_key("LINUX_SOURCE_PATH"))
    });

    let Some(extra) = extra else {
        return String::new();
    };

    let path = &extra.env_vars["LINUX_SOURCE_PATH"];
    let abs = if path.starts_with('/') {
        path.to_string()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path).to_string_lossy().to_string())
            .unwrap_or(path.to_string())
    };

    let target = std::path::PathBuf::from(&abs);
    if target.is_dir() {
        eprintln!("  Linux 源码路径（来自配置）: {abs}");
        return abs;
    }

    match cache.ensure_linux_source(&target).await {
        Ok(dir) => dir.to_string_lossy().to_string(),
        Err(e) => {
            eprintln!("  警告：Linux 源码准备失败: {e}");
            String::new()
        }
    }
}

fn token_for_platform(config: &AppConfig, platform: Platform) -> String {
    match platform {
        Platform::GitHub => config.github.token.clone().unwrap_or_default(),
        Platform::Gitee => config.gitee.token.clone().unwrap_or_default(),
        Platform::Gitea => config.gitea.token.clone().unwrap_or_default(),
    }
}
