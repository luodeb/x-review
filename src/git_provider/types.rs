use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub body: Option<String>,
    pub author: String,
    pub source_branch: String,
    pub target_branch: String,
    pub state: String,
    pub url: String,
    pub created_at: String,
    pub updated_at: String,
    // Repo info for git clone/cache
    pub base_clone_url: String,
    pub head_clone_url: String,
    pub base_repo_full_name: String,
    pub head_repo_full_name: String,
    pub head_sha: String,
}

impl PullRequest {
    pub fn is_fork(&self) -> bool {
        self.base_repo_full_name != self.head_repo_full_name
    }

    pub fn cache_dir_name(&self) -> String {
        self.base_repo_full_name.replace('/', "--")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub additions: u32,
    pub deletions: u32,
    pub patch: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FileStatus {
    Added,
    Modified,
    Removed,
    Renamed,
    Copied,
    Changed,
    Unchanged,
}

impl std::fmt::Display for FileStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Added => write!(f, "added"),
            Self::Modified => write!(f, "modified"),
            Self::Removed => write!(f, "removed"),
            Self::Renamed => write!(f, "renamed"),
            Self::Copied => write!(f, "copied"),
            Self::Changed => write!(f, "changed"),
            Self::Unchanged => write!(f, "unchanged"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    pub id: u64,
    pub author: String,
    pub body: String,
    pub created_at: String,
    pub file: Option<String>,
    pub line: Option<u64>,
    pub is_review_comment: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlineComment {
    pub path: String,
    /// Source code line number (for GitHub/Gitea review context)
    pub line: u64,
    /// Position in the diff (1-indexed, required by Gitee)
    pub position: Option<u64>,
    /// Head commit SHA (required by Gitee for inline comments)
    pub commit_sha: Option<String>,
    pub body: String,
    pub side: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedPrUrl {
    pub platform: Platform,
    pub host: String,
    pub owner: String,
    pub repo: String,
    pub pr_number: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    GitHub,
    Gitee,
    Gitea,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewEvent {
    Approve,
    RequestChanges,
    Comment,
}

impl std::fmt::Display for ReviewEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Approve => write!(f, "APPROVE"),
            Self::RequestChanges => write!(f, "REQUEST_CHANGES"),
            Self::Comment => write!(f, "COMMENT"),
        }
    }
}

impl ParsedPrUrl {
    pub fn parse(input: &str) -> crate::error::Result<Self> {
        let url = url::Url::parse(input)
            .map_err(|e| crate::error::XReviewError::UrlParse(e.to_string()))?;

        let host = url.host_str().ok_or_else(|| {
            crate::error::XReviewError::UrlParse("Missing host in URL".into())
        })?;

        let segments: Vec<&str> = url.path_segments().ok_or_else(|| {
            crate::error::XReviewError::UrlParse("Invalid URL path".into())
        })?.collect();

        if segments.len() < 4 {
            return Err(crate::error::XReviewError::UrlParse(
                "Expected URL format: https://host/owner/repo/pull/N".into(),
            ));
        }

        let owner = segments[0].to_string();
        let repo = segments[1].to_string();
        let _pull_keyword = segments[2];
        let pr_number: u64 = segments[3].parse().map_err(|_| {
            crate::error::XReviewError::UrlParse(format!("Invalid PR number: {}", segments[3]))
        })?;

        let platform = if host == "github.com" {
            Platform::GitHub
        } else if host == "gitee.com" {
            Platform::Gitee
        } else {
            Platform::Gitea
        };

        Ok(Self {
            platform,
            host: host.to_string(),
            owner,
            repo,
            pr_number,
        })
    }
}
