use crate::error::{Result, XReviewError};
use crate::git_provider::*;
use async_trait::async_trait;

pub struct GiteaProvider {
    owner: String,
    repo: String,
    pr_number: u64,
    base_url: String,
    client: reqwest::Client,
    token: String,
}

impl GiteaProvider {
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
        format!("{}/api/v1{}", self.base_url, path)
    }
}

#[async_trait]
impl GitProvider for GiteaProvider {
    fn platform(&self) -> Platform {
        Platform::Gitea
    }

    async fn get_pr(&self) -> Result<PullRequest> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}",
            self.owner, self.repo, self.pr_number
        ));
        let resp: serde_json::Value = self
            .client
            .get(&url)
            .header("Authorization", format!("token {}", self.token))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea get PR: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea parse PR: {e}")))?;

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
                .unwrap_or_default()
                .to_string(),
            head_clone_url: resp["head"]["repo"]["clone_url"]
                .as_str()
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
            .header("Authorization", format!("token {}", self.token))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea list files: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea parse files: {e}")))?;

        Ok(resp
            .into_iter()
            .map(|f| FileDiff {
                path: f["filename"].as_str().unwrap_or_default().to_string(),
                old_path: f["previous_filename"].as_str().map(String::from),
                status: gitea_status(f["status"].as_str().unwrap_or_default()),
                additions: f["additions"].as_u64().unwrap_or(0) as u32,
                deletions: f["deletions"].as_u64().unwrap_or(0) as u32,
                patch: f["patch"].as_str().map(String::from),
                language: super::github::detect_language(
                    f["filename"].as_str().unwrap_or_default(),
                ),
            })
            .collect())
    }

    async fn get_pr_diff(&self) -> Result<String> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}",
            self.owner, self.repo, self.pr_number
        ));
        let resp = self
            .client
            .get(&url)
            .header("Authorization", format!("token {}", self.token))
            .header("Accept", "application/vnd.github.v3.diff")
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea get diff: {e}")))?;
        Ok(resp
            .text()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea read diff: {e}")))?)
    }

    async fn get_comments(&self) -> Result<Vec<Comment>> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/issues/{}/comments",
            self.owner, self.repo, self.pr_number
        ));
        let resp: Vec<serde_json::Value> = self
            .client
            .get(&url)
            .header("Authorization", format!("token {}", self.token))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea comments: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea parse comments: {e}")))?;

        Ok(resp
            .into_iter()
            .map(|c| Comment {
                id: c["id"].as_u64().unwrap_or(0),
                author: c["user"]["login"].as_str().unwrap_or_default().to_string(),
                body: c["body"].as_str().unwrap_or_default().to_string(),
                created_at: c["created_at"].as_str().unwrap_or_default().to_string(),
                file: None,
                line: None,
                is_review_comment: false,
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
            .header("Authorization", format!("token {}", self.token))
            .json(&serde_json::json!({ "body": body }))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea post comment: {e}")))?;
        Ok(())
    }

    async fn post_inline_comment(&self, comment: InlineComment) -> Result<()> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}/comments",
            self.owner, self.repo, self.pr_number
        ));
        self.client
            .post(&url)
            .header("Authorization", format!("token {}", self.token))
            .json(&serde_json::json!({
                "body": comment.body,
                "path": comment.path,
                "line": comment.line,
                "side": comment.side.unwrap_or_else(|| "RIGHT".into()),
            }))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea post inline comment: {e}")))?;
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
            .header("Authorization", format!("token {}", self.token))
            .json(&json)
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea update PR: {e}")))?;
        Ok(())
    }

    async fn add_labels(&self, labels: &[String]) -> Result<()> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/issues/{}/labels",
            self.owner, self.repo, self.pr_number
        ));
        self.client
            .post(&url)
            .header("Authorization", format!("token {}", self.token))
            .json(&serde_json::json!({ "labels": labels }))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea add labels: {e}")))?;
        Ok(())
    }

    async fn get_file_content(&self, path: &str, sha: &str) -> Result<String> {
        let url = self.api_url(&format!(
            "/repos/{}/{}/contents/{}?ref={}",
            self.owner, self.repo, path, sha
        ));
        let resp: serde_json::Value = self
            .client
            .get(&url)
            .header("Authorization", format!("token {}", self.token))
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea get file content: {e}")))?
            .json()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea parse file content: {e}")))?;
        let content_b64 = resp["content"]
            .as_str()
            .ok_or_else(|| XReviewError::Api("Missing content in file response".into()))?;
        let bytes: Vec<u8> = base64::Engine::decode(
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
        let url = self.api_url(&format!(
            "/repos/{}/{}/pulls/{}/reviews",
            self.owner, self.repo, self.pr_number
        ));

        let review_comments: Vec<serde_json::Value> = comments
            .into_iter()
            .map(|c| {
                let mut obj = serde_json::json!({
                    "body": c.body,
                    "path": c.path,
                });
                if let Some(pos) = c.position {
                    obj["position"] = serde_json::Value::Number(pos.into());
                } else {
                    obj["new_position"] = serde_json::Value::Number(c.line.into());
                }
                obj
            })
            .collect();

        let payload = serde_json::json!({
            "body": body,
            "event": event.to_string(),
            "comments": review_comments,
        });

        self.client
            .post(&url)
            .header("Authorization", format!("token {}", self.token))
            .json(&payload)
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("Gitea create review: {e}")))?;
        Ok(())
    }
}

fn gitea_status(status: &str) -> FileStatus {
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
