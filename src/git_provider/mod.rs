pub mod gitea;
pub mod gitee;
pub mod github;
pub mod types;

pub use types::*;

use crate::config::AppConfig;
use crate::error::Result;
use async_trait::async_trait;

/// Compute the diff position (1-indexed) for a given file + source line.
/// Walks through diff hunks to find the position in the unified diff.
pub fn compute_diff_position(
    diff_files: &[FileDiff],
    file_path: &str,
    line: Option<u64>,
) -> Option<u64> {
    let diff = diff_files
        .iter()
        .find(|f| f.path == file_path)?
        .patch
        .as_ref()?;
    let target_line = line?;

    let mut current_new_line: u64 = 0;
    let mut position: u64 = 0;

    for diff_line in diff.lines() {
        position += 1;

        if let Some(rest) = diff_line.strip_prefix("@@ ") {
            if let Some(plus_part) = rest.split('+').nth(1)
                && let Some(start_line) = plus_part.split(',').next()
                && let Ok(n) = start_line.parse::<u64>()
            {
                current_new_line = n.saturating_sub(1);
            }
            continue;
        }

        if diff_line.starts_with('+') || diff_line.starts_with(' ') {
            current_new_line += 1;
            if current_new_line == target_line {
                return Some(position);
            }
        } else if diff_line.starts_with('-') && current_new_line + 1 == target_line {
            return Some(position);
        }
    }

    None
}

#[async_trait]
pub trait GitProvider: Send + Sync {
    fn platform(&self) -> Platform;

    async fn get_pr(&self) -> Result<PullRequest>;

    async fn get_diff_files(&self) -> Result<Vec<FileDiff>>;

    async fn get_pr_diff(&self) -> Result<String>;

    async fn get_comments(&self) -> Result<Vec<Comment>>;

    async fn post_comment(&self, body: &str) -> Result<()>;

    async fn post_inline_comment(&self, comment: InlineComment) -> Result<()>;

    async fn update_description(&self, title: Option<&str>, body: Option<&str>) -> Result<()>;

    async fn add_labels(&self, labels: &[String]) -> Result<()>;

    async fn get_languages(&self) -> Result<Vec<String>>;

    /// Create a review with multiple inline comments in a single batch.
    async fn create_review_with_comments(
        &self,
        body: &str,
        event: ReviewEvent,
        comments: Vec<InlineComment>,
    ) -> Result<()>;

    /// Post a code suggestion on a specific line. The suggestion is formatted as
    /// a Gitee/GitHub-recognized suggestion block that the PR author can accept.
    async fn get_file_content(&self, path: &str, sha: &str) -> Result<String>;

    /// Post a code suggestion on a specific line. The suggestion is formatted as
    /// a Gitee/GitHub-recognized suggestion block that the PR author can accept.
    async fn post_code_suggestion(
        &self,
        path: &str,
        line: u64,
        suggested_code: &str,
        description: &str,
    ) -> Result<()> {
        let body = format!("{description}\n\n```suggestion\n{suggested_code}\n```");
        self.post_inline_comment(InlineComment {
            path: path.to_string(),
            line,
            position: None,
            commit_sha: None,
            body,
            side: None,
        })
        .await
    }
}

/// Annotate a unified diff with new-file line numbers.
///
/// Each context line (space prefix) and added line (+ prefix) gets a `L{n}` prefix
/// so the AI can reference exact line numbers without guessing from hunk headers.
/// Removed lines and diff headers are left unchanged.
///
/// Input:
/// ```diff
/// @@ -50,3 +50,5 @@ fn foo() {
///  context
/// -old
/// +new1
/// +new2
/// ```
///
/// Output:
/// ```diff
/// @@ -50,3 +50,5 @@ fn foo() {
/// L50  context
/// -old
/// L52 +new1
/// L53 +new2
/// ```
pub fn annotate_diff_lines(diff: &str) -> String {
    let mut result = String::with_capacity(diff.len() + diff.len() / 8);
    let mut new_line: u64 = 0;

    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("@@ ") {
            // Parse @@ -old_start[,old_count] +new_start[,new_count] @@
            if let Some(plus_part) = rest.split('+').nth(1)
                && let Some(start_str) = plus_part.split(',').next()
                && let Ok(n) = start_str.trim().parse::<u64>()
            {
                new_line = n.saturating_sub(1);
            }
            result.push_str(line);
            result.push('\n');
        } else if line.starts_with('+') || line.starts_with(' ') {
            new_line += 1;
            result.push_str("L");
            let _ = write!(result, "{new_line} {line}\n");
        } else {
            result.push_str(line);
            result.push('\n');
        }
    }

    result
}

use std::fmt::Write;

pub fn create_provider(pr_url: &str, config: &AppConfig) -> Result<Box<dyn GitProvider>> {
    let parsed = ParsedPrUrl::parse(pr_url)?;

    let provider: Box<dyn GitProvider> = match parsed.platform {
        Platform::GitHub => {
            let token = config.github.token.as_deref().ok_or_else(|| {
                crate::error::XReviewError::Config(
                    "GitHub token not set. Set X_REVIEW_GITHUB_TOKEN in .env".into(),
                )
            })?;
            Box::new(github::GitHubProvider::new(
                &parsed.owner,
                &parsed.repo,
                parsed.pr_number,
                token,
            )?)
        }
        Platform::Gitee => {
            let token = config.gitee.token.as_deref().ok_or_else(|| {
                crate::error::XReviewError::Config(
                    "Gitee token not set. Set X_REVIEW_GITEE_TOKEN in .env".into(),
                )
            })?;
            Box::new(gitee::GiteeProvider::new(
                &parsed.owner,
                &parsed.repo,
                parsed.pr_number,
                &config.gitee.url,
                token,
            )?)
        }
        Platform::Gitea => {
            let token = config.gitea.token.as_deref().ok_or_else(|| {
                crate::error::XReviewError::Config(
                    "Gitea token not set. Set X_REVIEW_GITEA_TOKEN in .env".into(),
                )
            })?;
            Box::new(gitea::GiteaProvider::new(
                &parsed.owner,
                &parsed.repo,
                parsed.pr_number,
                &config.gitea.url,
                token,
            )?)
        }
    };

    Ok(provider)
}
