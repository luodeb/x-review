use crate::error::{Result, XReviewError};
use crate::git_provider::*;
use async_trait::async_trait;

pub struct GitHubProvider {
    owner: String,
    repo: String,
    pr_number: u64,
    client: octocrab::Octocrab,
    token: String,
}

impl GitHubProvider {
    pub fn new(owner: &str, repo: &str, pr_number: u64, token: &str) -> Result<Self> {
        let client = octocrab::Octocrab::builder()
            .personal_token(token.to_string())
            .build()
            .map_err(|e| {
                XReviewError::GitProvider(format!("Failed to create GitHub client: {e}"))
            })?;
        Ok(Self {
            owner: owner.to_string(),
            repo: repo.to_string(),
            pr_number,
            client,
            token: token.to_string(),
        })
    }
}

#[async_trait]
impl GitProvider for GitHubProvider {
    fn platform(&self) -> Platform {
        Platform::GitHub
    }

    async fn get_pr(&self) -> Result<PullRequest> {
        let pr = self
            .client
            .pulls(&self.owner, &self.repo)
            .get(self.pr_number)
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub get PR: {e}")))?;

        Ok(PullRequest {
            number: pr.number,
            title: pr.title.clone().unwrap_or_default(),
            body: pr.body.clone(),
            author: pr
                .user
                .as_ref()
                .map(|u| u.login.clone())
                .unwrap_or_default(),
            source_branch: pr.head.ref_field.clone(),
            target_branch: pr.base.ref_field.clone(),
            state: pr
                .state
                .map(|s| format!("{s:?}").to_lowercase())
                .unwrap_or_default(),
            url: pr.html_url.map(|u| u.to_string()).unwrap_or_default(),
            created_at: pr.created_at.map(|t| t.to_rfc3339()).unwrap_or_default(),
            updated_at: pr.updated_at.map(|t| t.to_rfc3339()).unwrap_or_default(),
            base_clone_url: pr
                .base
                .repo
                .as_ref()
                .and_then(|r| r.clone_url.as_ref().map(|u| u.to_string()))
                .unwrap_or_else(|| format!("https://github.com/{}/{}.git", self.owner, self.repo)),
            head_clone_url: pr
                .head
                .repo
                .as_ref()
                .and_then(|r| r.clone_url.as_ref().map(|u| u.to_string()))
                .unwrap_or_else(|| format!("https://github.com/{}/{}.git", self.owner, self.repo)),
            base_repo_full_name: pr
                .base
                .repo
                .as_ref()
                .map(|r| {
                    format!(
                        "{}/{}",
                        r.owner
                            .as_ref()
                            .map(|o| o.login.as_str())
                            .unwrap_or(&self.owner),
                        r.name
                    )
                })
                .unwrap_or_else(|| format!("{}/{}", self.owner, self.repo)),
            head_repo_full_name: pr
                .head
                .repo
                .as_ref()
                .map(|r| {
                    format!(
                        "{}/{}",
                        r.owner
                            .as_ref()
                            .map(|o| o.login.as_str())
                            .unwrap_or(&self.owner),
                        r.name
                    )
                })
                .unwrap_or_else(|| format!("{}/{}", self.owner, self.repo)),
            head_sha: pr.head.sha.to_string(),
        })
    }

    async fn get_diff_files(&self) -> Result<Vec<FileDiff>> {
        let files = self
            .client
            .pulls(&self.owner, &self.repo)
            .list_files(self.pr_number)
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub list files: {e}")))?;

        Ok(files
            .into_iter()
            .map(|f| {
                let filename = f.filename.clone();
                FileDiff {
                    path: f.filename,
                    old_path: None,
                    status: convert_status(&f.status),
                    additions: f.additions as u32,
                    deletions: f.deletions as u32,
                    patch: f.patch,
                    language: detect_language(&filename),
                }
            })
            .collect())
    }

    async fn get_pr_diff(&self) -> Result<String> {
        let url = format!(
            "https://api.github.com/repos/{}/{}/pulls/{}",
            self.owner, self.repo, self.pr_number
        );
        let resp = reqwest::Client::new()
            .get(&url)
            .header("Accept", "application/vnd.github.v3.diff")
            .header("Authorization", format!("Bearer {}", self.token))
            .header("User-Agent", "x-review")
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub get diff: {e}")))?;
        Ok(resp
            .text()
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub read diff: {e}")))?)
    }

    async fn get_comments(&self) -> Result<Vec<Comment>> {
        let mut all_comments = Vec::new();

        let issue_page = self
            .client
            .issues(&self.owner, &self.repo)
            .list_comments(self.pr_number)
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub issue comments: {e}")))?;

        for c in issue_page.items {
            all_comments.push(Comment {
                id: c.id.0,
                author: c.user.login.clone(),
                body: c.body.clone().unwrap_or_default(),
                created_at: c.created_at.to_rfc3339(),
                file: None,
                line: None,
                is_review_comment: false,
            });
        }

        let review_page = self
            .client
            .pulls(&self.owner, &self.repo)
            .list_comments(Some(self.pr_number))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub review comments: {e}")))?;

        for c in review_page.items {
            all_comments.push(Comment {
                id: c.id.0,
                author: c.user.clone().map(|u| u.login).unwrap_or_default(),
                body: c.body.clone(),
                created_at: c.created_at.to_rfc3339(),
                file: Some(c.path.clone()),
                line: c.line.or(c.original_line),
                is_review_comment: true,
            });
        }

        Ok(all_comments)
    }

    async fn post_comment(&self, body: &str) -> Result<()> {
        self.client
            .issues(&self.owner, &self.repo)
            .create_comment(self.pr_number, body)
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub post comment: {e}")))?;
        Ok(())
    }

    async fn post_inline_comment(&self, comment: InlineComment) -> Result<()> {
        let pr = self
            .client
            .pulls(&self.owner, &self.repo)
            .get(self.pr_number)
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub get PR for commit: {e}")))?;

        let body = serde_json::json!({
            "body": comment.body,
            "commit_id": pr.head.sha,
            "path": comment.path,
            "line": comment.line,
            "side": comment.side.unwrap_or_else(|| "RIGHT".into()),
        });

        let url = format!(
            "https://api.github.com/repos/{}/{}/pulls/{}/comments",
            self.owner, self.repo, self.pr_number
        );
        self.client
            ._post(url, Some(&body))
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub post inline comment: {e}")))?;
        Ok(())
    }

    async fn update_description(&self, title: Option<&str>, body: Option<&str>) -> Result<()> {
        let handler = self.client.pulls(&self.owner, &self.repo);
        let mut update_builder = handler.update(self.pr_number);

        if let Some(t) = title {
            update_builder = update_builder.title(t);
        }
        if let Some(b) = body {
            update_builder = update_builder.body(b);
        }

        update_builder
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub update PR: {e}")))?;
        Ok(())
    }

    async fn add_labels(&self, labels: &[String]) -> Result<()> {
        self.client
            .issues(&self.owner, &self.repo)
            .add_labels(self.pr_number, labels)
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub add labels: {e}")))?;
        Ok(())
    }

    async fn get_file_content(&self, path: &str, sha: &str) -> Result<String> {
        let url = format!(
            "https://api.github.com/repos/{}/{}/contents/{}?ref={}",
            self.owner, self.repo, path, sha
        );
        let resp: serde_json::Value = reqwest::Client::new()
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("User-Agent", "x-review")
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub get file content: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub parse file content: {e}")))?;
        let content_b64 = resp["content"]
            .as_str()
            .ok_or_else(|| XReviewError::Api("Missing content in file response".into()))?;
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            content_b64.replace('\n', ""),
        )
        .map_err(|e| XReviewError::Api(format!("Base64 decode failed: {e}")))?;
        String::from_utf8(bytes).map_err(|e| XReviewError::Api(format!("UTF-8 decode failed: {e}")))
    }

    async fn get_languages(&self) -> Result<Vec<String>> {
        let files = self.get_diff_files().await?;
        let langs: Vec<String> = files
            .iter()
            .filter_map(|f| f.language.clone())
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        Ok(langs)
    }

    async fn create_review_with_comments(
        &self,
        body: &str,
        event: ReviewEvent,
        comments: Vec<InlineComment>,
    ) -> Result<()> {
        let pr = self
            .client
            .pulls(&self.owner, &self.repo)
            .get(self.pr_number)
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub get PR for review: {e}")))?;

        let event_str = match event {
            ReviewEvent::Approve => "APPROVE",
            ReviewEvent::RequestChanges => "REQUEST_CHANGES",
            ReviewEvent::Comment => "COMMENT",
        };

        let review_comments: Vec<serde_json::Value> = comments
            .into_iter()
            .map(|c| {
                let mut obj = serde_json::json!({
                    "body": c.body,
                    "path": c.path,
                    "side": c.side.unwrap_or_else(|| "RIGHT".into()),
                });
                if let Some(pos) = c.position {
                    obj["position"] = serde_json::Value::Number(pos.into());
                } else {
                    obj["line"] = serde_json::Value::Number(c.line.into());
                }
                obj
            })
            .collect();

        let payload = serde_json::json!({
            "body": body,
            "event": event_str,
            "commit_id": pr.head.sha,
            "comments": review_comments,
        });

        let url = format!(
            "https://api.github.com/repos/{}/{}/pulls/{}/reviews",
            self.owner, self.repo, self.pr_number
        );
        self.client
            ._post(url, Some(&payload))
            .await
            .map_err(|e| XReviewError::Api(format!("GitHub create review: {e}")))?;
        Ok(())
    }
}

fn convert_status(status: &octocrab::models::repos::DiffEntryStatus) -> FileStatus {
    match status {
        octocrab::models::repos::DiffEntryStatus::Added => FileStatus::Added,
        octocrab::models::repos::DiffEntryStatus::Modified => FileStatus::Modified,
        octocrab::models::repos::DiffEntryStatus::Removed => FileStatus::Removed,
        octocrab::models::repos::DiffEntryStatus::Renamed => FileStatus::Renamed,
        octocrab::models::repos::DiffEntryStatus::Copied => FileStatus::Copied,
        octocrab::models::repos::DiffEntryStatus::Changed => FileStatus::Changed,
        octocrab::models::repos::DiffEntryStatus::Unchanged => FileStatus::Unchanged,
        _ => FileStatus::Unchanged,
    }
}

pub fn detect_language(path: &str) -> Option<String> {
    let ext = path.rsplit('.').next()?;
    Some(match ext {
        "rs" => "Rust".into(),
        "py" => "Python".into(),
        "js" | "jsx" => "JavaScript".into(),
        "ts" | "tsx" => "TypeScript".into(),
        "go" => "Go".into(),
        "java" => "Java".into(),
        "kt" => "Kotlin".into(),
        "c" | "h" => "C".into(),
        "cpp" | "cc" | "cxx" | "hpp" => "C++".into(),
        "rb" => "Ruby".into(),
        "php" => "PHP".into(),
        "swift" => "Swift".into(),
        "sh" | "bash" => "Shell".into(),
        "toml" => "TOML".into(),
        "yaml" | "yml" => "YAML".into(),
        "json" => "JSON".into(),
        "md" => "Markdown".into(),
        "css" | "scss" | "less" => "CSS".into(),
        "html" => "HTML".into(),
        "sql" => "SQL".into(),
        _ => return None,
    })
}
