use crate::error::{Result, XReviewError};
use crate::git_provider::*;
use async_trait::async_trait;

pub struct GiteeProvider {
    owner: String,
    repo: String,
    pr_number: u64,
    base_url: String,
    client: reqwest::Client,
    token: String,
}

impl GiteeProvider {
    pub fn new(
        owner: &str,
        repo: &str,
        pr_number: u64,
        base_url: &str,
        token: &str,
    ) -> Result<Self> {
        let client = reqwest::Client::new();
        Ok(Self {
            owner: owner.to_string(),
            repo: repo.to_string(),
            pr_number,
            base_url: base_url.trim_end_matches('/').to_string(),
            client,
            token: token.to_string(),
        })
    }

    fn api_url(&self, path: &str) -> String {
        format!("{}/api/v5{}", self.base_url, path)
    }

    /// Fetch the head commit SHA for this PR (needed for inline comments).
    async fn get_head_sha(&self) -> Result<String> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}",
            self.owner, self.repo, self.pr_number
        ));
        let resp: serde_json::Value = self
            .client
            .get(&url)
            .query(&[("access_token", &self.token)])
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee get PR for SHA: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee parse PR SHA: {e}")))?;
        resp["head"]["sha"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| XReviewError::Api("Missing head.sha in Gitee PR response".into()))
    }
}

#[async_trait]
impl GitProvider for GiteeProvider {
    fn platform(&self) -> Platform {
        Platform::Gitee
    }

    async fn get_pr(&self) -> Result<PullRequest> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}",
            self.owner, self.repo, self.pr_number
        ));
        let resp: serde_json::Value = self
            .client
            .get(&url)
            .query(&[("access_token", &self.token)])
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee get PR: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee parse PR: {e}")))?;

        Ok(PullRequest {
            number: resp["number"].as_u64().unwrap_or(self.pr_number),
            title: resp["title"].as_str().unwrap_or_default().to_string(),
            body: resp["body"].as_str().map(String::from),
            author: resp["user"]["login"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            source_branch: resp["head"]["ref"].as_str().unwrap_or_default().to_string(),
            target_branch: resp["base"]["ref"].as_str().unwrap_or_default().to_string(),
            state: resp["state"].as_str().unwrap_or_default().to_string(),
            url: resp["html_url"].as_str().unwrap_or_default().to_string(),
            created_at: resp["created_at"].as_str().unwrap_or_default().to_string(),
            updated_at: resp["updated_at"].as_str().unwrap_or_default().to_string(),
            base_clone_url: resp["base"]["repo"]["clone_url"]
                .as_str()
                .or_else(|| resp["base"]["repo"]["html_url"].as_str())
                .unwrap_or_default()
                .to_string(),
            head_clone_url: resp["head"]["repo"]["clone_url"]
                .as_str()
                .or_else(|| resp["head"]["repo"]["html_url"].as_str())
                .unwrap_or_default()
                .to_string(),
            base_repo_full_name: resp["base"]["repo"]["full_name"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            head_repo_full_name: resp["head"]["repo"]["full_name"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            head_sha: resp["head"]["sha"].as_str().unwrap_or_default().to_string(),
        })
    }

    async fn get_diff_files(&self) -> Result<Vec<FileDiff>> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}/files",
            self.owner, self.repo, self.pr_number
        ));
        let resp: Vec<serde_json::Value> = self
            .client
            .get(&url)
            .query(&[("access_token", &self.token)])
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee list files: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee parse files: {e}")))?;

        Ok(resp
            .into_iter()
            .map(|f| {
                let filename = f["filename"].as_str().unwrap_or_default().to_string();
                // Gitee: patch can be {"diff": "..."} object or a string
                let patch = if f["patch"].is_string() {
                    f["patch"].as_str().map(String::from)
                } else if f["patch"]["diff"].is_string() {
                    f["patch"]["diff"].as_str().map(String::from)
                } else {
                    None
                };
                // Gitee: additions/deletions may be strings or numbers
                let additions = f["additions"]
                    .as_u64()
                    .or_else(|| f["additions"].as_str().and_then(|s| s.parse().ok()))
                    .unwrap_or(0) as u32;
                let deletions = f["deletions"]
                    .as_u64()
                    .or_else(|| f["deletions"].as_str().and_then(|s| s.parse().ok()))
                    .unwrap_or(0) as u32;
                // Gitee: status can be null, infer from new_file/deleted_file/renamed_file
                let status = if f["new_file"].as_bool() == Some(true) {
                    FileStatus::Added
                } else if f["deleted_file"].as_bool() == Some(true) {
                    FileStatus::Removed
                } else if f["renamed_file"].as_bool() == Some(true) {
                    FileStatus::Renamed
                } else {
                    f["status"]
                        .as_str()
                        .map(gitee_status)
                        .unwrap_or(FileStatus::Modified)
                };

                FileDiff {
                    path: filename.clone(),
                    old_path: f["old_path"]
                        .as_str()
                        .filter(|p| *p != filename)
                        .map(String::from),
                    status,
                    additions,
                    deletions,
                    patch,
                    language: super::github::detect_language(&filename),
                }
            })
            .collect())
    }

    async fn get_pr_diff(&self) -> Result<String> {
        let files = self.get_diff_files().await?;
        let mut diff = String::new();
        for f in &files {
            if let Some(patch) = &f.patch {
                diff.push_str(&format!("diff --git a/{} b/{}\n", f.path, f.path));
                diff.push_str(&format!("--- a/{}\n", f.path));
                diff.push_str(&format!("+++ b/{}\n", f.path));
                diff.push_str(patch);
                diff.push('\n');
            }
        }
        if diff.is_empty() {
            // Fallback: try the API with Accept: application/vnd.github.v3.diff
            let url = self.api_url(&format!(
                "/repos/{}/{}/pulls/{}",
                self.owner, self.repo, self.pr_number
            ));
            let resp = self
                .client
                .get(&url)
                .query(&[("access_token", &self.token)])
                .header("Accept", "text/plain")
                .send()
                .await
                .map_err(|e| XReviewError::Api(format!("Gitee get diff: {e}")))?;
            return resp
                .text()
                .await
                .map_err(|e| XReviewError::Api(format!("Gitee read diff: {e}")));
        }
        Ok(diff)
    }

    async fn get_comments(&self) -> Result<Vec<Comment>> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}/comments",
            self.owner, self.repo, self.pr_number
        ));
        let resp: Vec<serde_json::Value> = self
            .client
            .get(&url)
            .query(&[
                ("access_token", &self.token),
                ("page", &"1".to_string()),
                ("per_page", &"100".to_string()),
            ])
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee comments: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee parse comments: {e}")))?;

        Ok(resp
            .into_iter()
            .map(|c| Comment {
                id: c["id"].as_u64().unwrap_or(0),
                author: c["user"]["login"].as_str().unwrap_or_default().to_string(),
                body: c["body"].as_str().unwrap_or_default().to_string(),
                created_at: c["created_at"].as_str().unwrap_or_default().to_string(),
                file: c["path"].as_str().map(String::from),
                line: c["line"].as_u64(),
                is_review_comment: c["path"].is_string(),
            })
            .collect())
    }

    async fn post_comment(&self, body: &str) -> Result<()> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/issues/{}/comments",
            self.owner, self.repo, self.pr_number
        ));
        self.client
            .post(&url)
            .query(&[("access_token", &self.token)])
            .json(&serde_json::json!({ "body": body }))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee post comment: {e}")))?;
        Ok(())
    }

    async fn update_description(&self, title: Option<&str>, body: Option<&str>) -> Result<()> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}",
            self.owner, self.repo, self.pr_number
        ));
        let mut json = serde_json::Map::new();
        if let Some(t) = title {
            json.insert("title".into(), serde_json::Value::String(t.into()));
        }
        if let Some(b) = body {
            json.insert("body".into(), serde_json::Value::String(b.into()));
        }
        self.client
            .patch(&url)
            .query(&[("access_token", &self.token)])
            .json(&json)
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee update PR: {e}")))?;
        Ok(())
    }

    async fn add_labels(&self, labels: &[String]) -> Result<()> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/issues/{}/labels",
            self.owner, self.repo, self.pr_number
        ));
        self.client
            .post(&url)
            .query(&[("access_token", &self.token)])
            .json(&serde_json::json!({ "labels": labels }))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee add labels: {e}")))?;
        Ok(())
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

    async fn get_file_content(&self, path: &str, sha: &str) -> Result<String> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/contents/{}",
            self.owner, self.repo, path
        ));
        let resp = self
            .client
            .get(&url)
            .query(&[("access_token", &self.token), ("ref", &sha.to_string())])
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee get file content: {e}")))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(XReviewError::Api(format!(
                "Gitee get file content failed ({}): {text}",
                status
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee parse file content: {e}")))?;

        // API returns {"content": "base64...", "encoding": "base64"}
        let content_b64 = json["content"]
            .as_str()
            .ok_or_else(|| XReviewError::Api("Missing content field in file response".into()))?;
        let bytes = base64_decode(content_b64)
            .map_err(|e| XReviewError::Api(format!("Base64 decode failed: {e}")))?;
        String::from_utf8(bytes).map_err(|e| XReviewError::Api(format!("UTF-8 decode failed: {e}")))
    }

    async fn post_inline_comment(&self, comment: InlineComment) -> Result<()> {
        let sha = match &comment.commit_sha {
            Some(s) => s.clone(),
            None => self.get_head_sha().await?,
        };

        let position = match comment.position {
            Some(pos) => Some(pos),
            None => {
                let diff_files = self.get_diff_files().await?;
                compute_diff_position(&diff_files, &comment.path, Some(comment.line))
            }
        };

        // Gitee requires `position` for inline comments.
        // If we can't compute it, fall back to a regular PR comment with file context.
        let Some(pos) = position else {
            let fallback_body = format!(
                "**对 `{}` 的评论（第 {} 行）：**\n\n{}",
                comment.path, comment.line, comment.body
            );
            eprintln!(
                "  警告：无法计算 {}:{} 的 diff 位置，已降级为普通评论",
                comment.path, comment.line
            );
            return self.post_comment(&fallback_body).await;
        };

        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}/comments",
            self.owner, self.repo, self.pr_number
        ));

        let body = serde_json::json!({
            "body": comment.body,
            "path": comment.path,
            "position": pos,
            "commit_id": sha,
        });

        let resp = self
            .client
            .post(&url)
            .query(&[("access_token", &self.token)])
            .json(&body)
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee post inline comment: {e}")))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(XReviewError::Api(format!(
                "Gitee post inline comment failed ({}): {text}",
                status
            )));
        }
        Ok(())
    }

    async fn create_review_with_comments(
        &self,
        body: &str,
        event: ReviewEvent,
        comments: Vec<InlineComment>,
    ) -> Result<()> {
        let sha = self.get_head_sha().await?;
        let diff_files = self.get_diff_files().await?;

        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}/review",
            self.owner, self.repo, self.pr_number
        ));

        let review_comments: Vec<serde_json::Value> = comments
            .into_iter()
            .filter_map(|c| {
                let pos = c
                    .position
                    .or_else(|| compute_diff_position(&diff_files, &c.path, Some(c.line)))?;
                Some(serde_json::json!({
                    "body": c.body,
                    "path": c.path,
                    "position": pos,
                }))
            })
            .collect();

        let payload = serde_json::json!({
            "body": body,
            "event": event.to_string(),
            "commit_id": sha,
            "comments": review_comments,
        });

        let resp = self
            .client
            .post(&url)
            .query(&[("access_token", &self.token)])
            .json(&payload)
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitee create review: {e}")))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(XReviewError::Api(format!(
                "Gitee create review failed ({}): {text}",
                status
            )));
        }
        Ok(())
    }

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

fn gitee_status(status: &str) -> FileStatus {
    match status {
        "added" => FileStatus::Added,
        "modified" => FileStatus::Modified,
        "removed" => FileStatus::Removed,
        "renamed" => FileStatus::Renamed,
        "copied" => FileStatus::Copied,
        "changed" => FileStatus::Changed,
        _ => FileStatus::Unchanged,
    }
}

fn base64_decode(input: &str) -> std::result::Result<Vec<u8>, base64::DecodeError> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(input.replace('\n', ""))
}
