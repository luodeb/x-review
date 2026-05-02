use crate::error::{Result, XReviewError};
use crate::git_provider::{Platform, PullRequest};
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[allow(dead_code)]
pub struct GitCache {
    cache_dir: PathBuf,
}

impl GitCache {
    pub fn new() -> Result<Self> {
        let cache_dir = match std::env::var("X_REVIEW_CACHE_DIR") {
            Ok(dir) => {
                let path = PathBuf::from(&dir);
                if path.is_relative() {
                    std::env::current_dir()
                        .map_err(|e| XReviewError::Api(format!("获取当前目录失败: {e}")))?
                        .join(dir)
                } else {
                    path
                }
            }
            Err(_) => std::env::current_dir()
                .map_err(|e| XReviewError::Api(format!("获取当前目录失败: {e}")))?
                .join(".x-review-cache"),
        };
        Ok(Self { cache_dir })
    }

    /// Prepare the cache: clone if needed, fetch both branches, checkout PR branch.
    /// Returns the path to the working directory.
    pub async fn prepare(
        &self,
        pr: &PullRequest,
        _platform: Platform,
        token: &str,
    ) -> Result<PathBuf> {
        let repo_dir = self.cache_dir.join(pr.cache_dir_name());

        if repo_dir.join(".git").exists() {
            self.update_existing(&repo_dir, pr, token).await?;
        } else {
            self.fresh_clone(&repo_dir, pr, token).await?;
        }

        // Checkout the PR branch
        if self
            .run_git(&repo_dir, &["checkout", &pr.source_branch])
            .await
            .is_err()
        {
            let branch_ref = if pr.is_fork() {
                format!("head/{}", pr.source_branch)
            } else {
                format!("origin/{}", pr.source_branch)
            };
            self.run_git(
                &repo_dir,
                &["checkout", "-b", &pr.source_branch, &branch_ref],
            )
            .await
            .map_err(|e| XReviewError::Api(format!("git checkout {}: {e}", pr.source_branch)))?;
        }

        Ok(repo_dir)
    }

    async fn fresh_clone(&self, repo_dir: &Path, pr: &PullRequest, token: &str) -> Result<()> {
        if let Some(parent) = repo_dir.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| XReviewError::Api(format!("创建缓存目录失败: {e}")))?;
        }

        let base_url = Self::auth_url(&pr.base_clone_url, token);
        eprintln!(
            "  克隆仓库: {} -> {}",
            pr.base_repo_full_name,
            repo_dir.display()
        );

        self.run_git(
            repo_dir.parent().unwrap_or(repo_dir),
            &["clone", &base_url, &repo_dir.to_string_lossy()],
        )
        .await
        .map_err(|e| XReviewError::Api(format!("git clone 失败: {e}")))?;

        self.run_git(repo_dir, &["fetch", "origin", &pr.target_branch])
            .await
            .map_err(|e| {
                XReviewError::Api(format!("git fetch origin {} 失败: {e}", pr.target_branch))
            })?;

        if pr.is_fork() {
            self.ensure_head_remote(repo_dir, &pr.head_clone_url, token)
                .await?;
            self.run_git(repo_dir, &["fetch", "head", &pr.source_branch])
                .await
                .map_err(|e| {
                    XReviewError::Api(format!("git fetch head {} 失败: {e}", pr.source_branch))
                })?;
        } else {
            self.run_git(repo_dir, &["fetch", "origin", &pr.source_branch])
                .await
                .map_err(|e| {
                    XReviewError::Api(format!("git fetch origin {} 失败: {e}", pr.source_branch))
                })?;
        }

        Ok(())
    }

    async fn update_existing(&self, repo_dir: &Path, pr: &PullRequest, token: &str) -> Result<()> {
        eprintln!("  更新缓存: {}", pr.base_repo_full_name);

        let base_url = Self::auth_url(&pr.base_clone_url, token);
        self.run_git(repo_dir, &["remote", "set-url", "origin", &base_url])
            .await?;

        self.run_git(repo_dir, &["fetch", "origin", &pr.target_branch])
            .await
            .map_err(|e| {
                XReviewError::Api(format!("git fetch origin {} 失败: {e}", pr.target_branch))
            })?;

        if pr.is_fork() {
            self.ensure_head_remote(repo_dir, &pr.head_clone_url, token)
                .await?;
            self.run_git(repo_dir, &["fetch", "head", &pr.source_branch])
                .await
                .map_err(|e| {
                    XReviewError::Api(format!("git fetch head {} 失败: {e}", pr.source_branch))
                })?;
        } else {
            self.run_git(repo_dir, &["fetch", "origin", &pr.source_branch])
                .await
                .map_err(|e| {
                    XReviewError::Api(format!("git fetch origin {} 失败: {e}", pr.source_branch))
                })?;
        }

        Ok(())
    }

    /// Add or update the "head" remote for fork PRs.
    async fn ensure_head_remote(
        &self,
        repo_dir: &Path,
        head_clone_url: &str,
        token: &str,
    ) -> Result<()> {
        let head_url = Self::auth_url(head_clone_url, token);
        if self
            .run_git(repo_dir, &["remote", "add", "head", &head_url])
            .await
            .is_err()
        {
            self.run_git(repo_dir, &["remote", "set-url", "head", &head_url])
                .await?;
        }
        Ok(())
    }

    fn auth_url(url: &str, token: &str) -> String {
        if url.starts_with("https://") {
            url.replacen("https://", &format!("https://oauth2:{token}@"), 1)
        } else if url.starts_with("http://") {
            url.replacen("http://", &format!("http://oauth2:{token}@"), 1)
        } else {
            url.to_string()
        }
    }

    /// Download and extract Linux kernel source into `target_dir`.
    /// Uses `--strip-components=1` so files land directly in target_dir.
    pub async fn ensure_linux_source(&self, target_dir: &Path) -> Result<PathBuf> {
        if target_dir.is_dir() {
            eprintln!("  Linux 源码已存在: {}", target_dir.display());
            return Ok(target_dir.to_path_buf());
        }

        let download_url = std::env::var("X_REVIEW_LINUX_SOURCE_URL").unwrap_or_else(|_| {
            "https://mirrors.tuna.tsinghua.edu.cn/kernel/v7.x/linux-7.0.tar.xz".to_string()
        });

        let file_name = download_url.rsplit('/').next().unwrap_or("linux.tar.xz");
        let archive_path = self.cache_dir.join(file_name);

        tokio::fs::create_dir_all(&self.cache_dir)
            .await
            .map_err(|e| XReviewError::Api(format!("创建缓存目录失败: {e}")))?;

        if !archive_path.exists() {
            eprintln!("  下载 Linux 源码: {}", download_url);
            self.download_file(&download_url, &archive_path).await?;
            eprintln!("  下载完成: {}", archive_path.display());
        }

        eprintln!("  解压 Linux 源码到: {}", target_dir.display());
        tokio::fs::create_dir_all(target_dir)
            .await
            .map_err(|e| XReviewError::Api(format!("创建目标目录失败: {e}")))?;

        let output = Command::new("tar")
            .args([
                "-xf",
                &archive_path.to_string_lossy(),
                "--strip-components=1",
                "-C",
                &target_dir.to_string_lossy(),
            ])
            .output()
            .await
            .map_err(|e| XReviewError::Api(format!("执行 tar 命令失败: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(XReviewError::Api(format!("tar 解压失败: {stderr}")));
        }

        eprintln!("  Linux 源码就绪: {}", target_dir.display());
        Ok(target_dir.to_path_buf())
    }

    async fn download_file(&self, url: &str, dest: &Path) -> Result<()> {
        let resp = reqwest::Client::builder()
            .user_agent("x-review/0.1")
            .build()
            .map_err(|e| XReviewError::Api(format!("创建 HTTP 客户端失败: {e}")))?
            .get(url)
            .send()
            .await
            .map_err(|e| XReviewError::Api(format!("下载失败: {e}")))?;

        if !resp.status().is_success() {
            return Err(XReviewError::Api(format!(
                "下载失败，HTTP 状态: {}",
                resp.status()
            )));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| XReviewError::Api(format!("读取下载数据失败: {e}")))?;

        tokio::fs::write(dest, &bytes)
            .await
            .map_err(|e| XReviewError::Api(format!("写入文件失败: {e}")))?;

        Ok(())
    }

    async fn run_git(&self, dir: &Path, args: &[&str]) -> Result<String> {
        let output = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .await
            .map_err(|e| XReviewError::Api(format!("执行 git 命令失败: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(XReviewError::Api(format!(
                "git {} 失败: {stderr}",
                args.join(" ")
            )));
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
}
