pub mod ask;
pub mod describe;
pub mod improve;
pub mod review;

use crate::config::AppConfig;
use crate::error::Result;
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
        profiles_dir: String::new(),
    })
}

/// Build prompt context with git cache for local file access.
/// Clones/fetches the repo, provides file list and cache path for AI to read on demand.
pub async fn build_prompt_context_with_cache(
    provider: &dyn GitProvider,
    config: &AppConfig,
) -> Result<(PromptContext, PullRequest)> {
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

    // Check if this project has a project-specific prompt that needs Linux source.
    let project_key = pr.base_repo_full_name.replace('/', "--");
    let needs_linux = check_project_needs_linux(&project_key);

    let linux_source_path = if needs_linux {
        match resolve_linux_source_from_env(&project_key) {
            Ok(path) => {
                // Env file defines the path — download into it if not present
                let target = std::path::PathBuf::from(&path);
                if target.is_dir() {
                    eprintln!("  Linux 源码路径（来自配置）: {path}");
                    path
                } else {
                    match cache.ensure_linux_source(&target).await {
                        Ok(dir) => dir.to_string_lossy().to_string(),
                        Err(e) => {
                            eprintln!("  警告：Linux 源码准备失败: {e}");
                            String::new()
                        }
                    }
                }
            }
            Err(()) => String::new(),
        }
    } else {
        String::new()
    };

    let profiles_dir = crate::prompts::resolve_projects_dir()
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
        profiles_dir,
    };

    Ok((ctx, pr))
}

fn token_for_platform(config: &AppConfig, platform: Platform) -> String {
    match platform {
        Platform::GitHub => config.github.token.clone().unwrap_or_default(),
        Platform::Gitee => config.gitee.token.clone().unwrap_or_default(),
        Platform::Gitea => config.gitea.token.clone().unwrap_or_default(),
    }
}

/// Check if a project needs Linux source by looking for a matching folder
/// in the review-profiles directory.
fn check_project_needs_linux(project_key: &str) -> bool {
    if let Some(dir) = crate::prompts::resolve_projects_dir() {
        return dir.join(project_key).join("pr_review_extra.hbs").exists();
    }
    false
}

/// Read `LINUX_SOURCE_PATH` from `review-profiles/{project}/env`.
/// Returns the resolved absolute path (may not exist yet — caller decides to download).
fn resolve_linux_source_from_env(project_key: &str) -> std::result::Result<String, ()> {
    let dir = crate::prompts::resolve_projects_dir().ok_or(())?;
    let env_file = dir.join(project_key).join("env");
    let content = std::fs::read_to_string(&env_file).map_err(|_| ())?;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "LINUX_SOURCE_PATH"
        {
            let path = value.trim().trim_matches('"');
            let abs = if path.starts_with('/') {
                path.to_string()
            } else {
                std::env::current_dir()
                    .map(|d| d.join(path).to_string_lossy().to_string())
                    .unwrap_or(path.to_string())
            };
            return Ok(abs);
        }
    }
    Err(())
}
