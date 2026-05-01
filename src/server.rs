use std::sync::Arc;

use rmcp::{
    ErrorData as McpError, ServerHandler, handler::server::router::tool::ToolRouter,
    handler::server::wrapper::Parameters, model::*, schemars::JsonSchema, serde::Deserialize, tool,
    tool_handler, tool_router,
};

use crate::ai_handler::AiHandler;
use crate::ai_handler::openai_handler::OpenAiHandler;
use crate::config::AppConfig;
use crate::git_provider::{InlineComment, ReviewEvent, create_provider};
use crate::prompts::PromptManager;

// ─── Tool parameter types ───────────────────────────────────────────

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PrUrlParams {
    #[schemars(
        description = "The full URL of the pull request (e.g. https://github.com/owner/repo/pull/123)"
    )]
    pub url: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PostCommentParams {
    pub url: String,
    #[schemars(description = "The comment body (Markdown supported)")]
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PostInlineCommentParams {
    pub url: String,
    #[schemars(description = "File path")]
    pub file: String,
    #[schemars(description = "Line number")]
    pub line: u64,
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PostCodeSuggestionParams {
    pub url: String,
    #[schemars(description = "File path to suggest a change for")]
    pub file: String,
    #[schemars(description = "Line number where the suggestion applies")]
    pub line: u64,
    #[schemars(description = "The suggested replacement code")]
    pub suggested_code: String,
    #[schemars(description = "Description of why this change is suggested")]
    pub description: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReviewCommentItem {
    #[schemars(description = "File path")]
    pub file: String,
    #[schemars(description = "Line number")]
    pub line: u64,
    pub body: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FetchFileContentParams {
    pub url: String,
    #[schemars(description = "文件路径")]
    pub file_path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateReviewParams {
    pub url: String,
    #[schemars(description = "Overall review summary")]
    pub body: String,
    #[schemars(
        description = "Review event: APPROVE, REQUEST_CHANGES, or COMMENT (default: COMMENT)"
    )]
    pub event: Option<String>,
    #[schemars(description = "List of inline comments to include in the review")]
    pub comments: Vec<ReviewCommentItem>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateDescriptionParams {
    pub url: String,
    pub title: Option<String>,
    pub body: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddLabelsParams {
    pub url: String,
    pub labels: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReviewParams {
    pub url: String,
    #[schemars(description = "Maximum number of findings (default from config)")]
    pub max_findings: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ImproveParams {
    pub url: String,
    #[schemars(description = "Number of suggestions (default from config)")]
    pub num_suggestions: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AskParams {
    pub url: String,
    #[schemars(description = "The question about the PR")]
    pub question: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadFileParams {
    #[schemars(description = "要读取的文件的绝对路径或相对于项目根目录的路径")]
    pub path: String,
    #[schemars(description = "起始行号（从 1 开始），不填则从文件开头读取")]
    pub offset: Option<u64>,
    #[schemars(description = "最多读取的行数，不填则读取全部")]
    pub limit: Option<u64>,
}

// ─── Server struct ──────────────────────────────────────────────────

#[derive(Clone)]
pub struct XReviewServer {
    config: Arc<AppConfig>,
    ai: Arc<dyn AiHandler>,
    prompts: Arc<PromptManager>,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

// ─── Tool definitions ───────────────────────────────────────────────

#[tool_router]
impl XReviewServer {
    pub fn new(config: AppConfig) -> anyhow::Result<Self> {
        let ai = OpenAiHandler::new(&config.ai)?;
        let prompts = PromptManager::new()?;
        Ok(Self {
            config: Arc::new(config),
            ai: Arc::new(ai),
            prompts: Arc::new(prompts),
            tool_router: Self::tool_router(),
        })
    }

    // ── Low-level data tools ──

    #[tool(description = "获取 Pull Request 元数据（标题、作者、分支、状态等）")]
    async fn fetch_pr(
        &self,
        Parameters(PrUrlParams { url }): Parameters<PrUrlParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let pr = provider
            .get_pr()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        serde_json::to_string_pretty(&pr).map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(description = "获取 Pull Request 的完整 diff/patch")]
    async fn fetch_pr_diff(
        &self,
        Parameters(PrUrlParams { url }): Parameters<PrUrlParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        provider
            .get_pr_diff()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(description = "列出 Pull Request 中所有变更文件及其增删行统计")]
    async fn fetch_pr_files(
        &self,
        Parameters(PrUrlParams { url }): Parameters<PrUrlParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let files = provider
            .get_diff_files()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        serde_json::to_string_pretty(&files)
            .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(description = "获取 Pull Request 的所有评论")]
    async fn fetch_pr_comments(
        &self,
        Parameters(PrUrlParams { url }): Parameters<PrUrlParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let comments = provider
            .get_comments()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        serde_json::to_string_pretty(&comments)
            .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(description = "在 Pull Request 上发表评论")]
    async fn post_comment(
        &self,
        Parameters(PostCommentParams { url, body }): Parameters<PostCommentParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        provider
            .post_comment(&body)
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok("评论发布成功".into())
    }

    #[tool(
        description = "从本地文件系统读取文件内容。在审查 PR 时，优先使用此工具读取变更文件和相关上下文文件的完整代码，而非依赖 diff 片段。支持指定行号范围。"
    )]
    async fn readfile(
        &self,
        Parameters(ReadFileParams {
            path,
            offset,
            limit,
        }): Parameters<ReadFileParams>,
    ) -> Result<String, McpError> {
        let path = if path.starts_with('/') {
            std::path::PathBuf::from(path)
        } else {
            std::env::current_dir()
                .map_err(|e| McpError::internal_error(format!("获取当前目录失败: {e}"), None))?
                .join(&path)
        };

        if !path.exists() {
            return Err(McpError::internal_error(
                format!("路径不存在: {}", path.display()),
                None,
            ));
        }

        if path.is_dir() {
            let mut dir = tokio::fs::read_dir(&path)
                .await
                .map_err(|e| McpError::internal_error(format!("读取目录失败: {e}"), None))?;

            let mut entries = Vec::new();
            while let Some(entry) = dir
                .next_entry()
                .await
                .map_err(|e| McpError::internal_error(format!("遍历目录失败: {e}"), None))?
            {
                entries.push(entry);
            }

            entries.sort_by_key(|e| e.file_name());

            let mut items = Vec::with_capacity(entries.len());
            for e in &entries {
                let name = e.file_name().to_string_lossy().to_string();
                let suffix = if e.file_type().await.map(|ft| ft.is_dir()).unwrap_or(false) {
                    "/"
                } else {
                    ""
                };
                items.push(format!("{name}{suffix}"));
            }

            return Ok(format!(
                "目录: {} (共 {} 项)\n{}",
                path.display(),
                items.len(),
                items.join("\n")
            ));
        }

        let content = tokio::fs::read_to_string(&path)
            .await
            .map_err(|e| McpError::internal_error(format!("读取文件失败: {e}"), None))?;

        let lines: Vec<&str> = content.lines().collect();
        let total_lines = lines.len();

        let start = offset.map(|o| (o as usize).saturating_sub(1)).unwrap_or(0);
        let end = limit
            .map(|l| (start + l as usize).min(total_lines))
            .unwrap_or(total_lines);

        if start >= total_lines {
            return Ok(format!(
                "文件共 {total_lines} 行，起始行 {offset:?} 超出范围"
            ));
        }

        let selected: Vec<String> = lines[start..end]
            .iter()
            .enumerate()
            .map(|(i, line)| format!("{:>6}\t{}", start + i + 1, line))
            .collect();

        let header = if offset.is_some() || limit.is_some() {
            format!(
                "文件: {} (第 {}-{} 行，共 {} 行)\n",
                path.display(),
                start + 1,
                end,
                total_lines
            )
        } else {
            format!("文件: {} (共 {} 行)\n", path.display(), total_lines)
        };

        Ok(format!("{}{}", header, selected.join("\n")))
    }

    #[tool(description = "在文件指定行发表行内审查评论")]
    async fn post_inline_comment(
        &self,
        Parameters(PostInlineCommentParams {
            url,
            file,
            line,
            body,
        }): Parameters<PostInlineCommentParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        provider
            .post_inline_comment(InlineComment {
                path: file,
                line,
                position: None,
                commit_sha: None,
                body,
                side: None,
            })
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok("行内评论发布成功".into())
    }

    #[tool(description = "更新 Pull Request 的标题和/或描述")]
    async fn update_pr_description(
        &self,
        Parameters(UpdateDescriptionParams { url, title, body }): Parameters<
            UpdateDescriptionParams,
        >,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        provider
            .update_description(title.as_deref(), body.as_deref())
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok("PR 描述更新成功".into())
    }

    #[tool(description = "为 Pull Request 添加标签")]
    async fn add_labels(
        &self,
        Parameters(AddLabelsParams { url, labels }): Parameters<AddLabelsParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        provider
            .add_labels(&labels)
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok("标签添加成功".into())
    }

    #[tool(description = "检测 Pull Request 中使用的编程语言")]
    async fn get_pr_languages(
        &self,
        Parameters(PrUrlParams { url }): Parameters<PrUrlParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let langs = provider
            .get_languages()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok(langs.join(", "))
    }

    #[tool(description = "读取 PR 分支中指定文件的完整内容，用于深入理解代码上下文")]
    async fn fetch_file_content(
        &self,
        Parameters(FetchFileContentParams { url, file_path }): Parameters<FetchFileContentParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let pr = provider
            .get_pr()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        provider
            .get_file_content(&file_path, &pr.head_sha)
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(
        description = "在指定行发布代码建议。PR 作者可以直接接受建议并提交更改。在审查中建议具体代码修复时优先使用此工具。"
    )]
    async fn post_code_suggestion(
        &self,
        Parameters(PostCodeSuggestionParams {
            url,
            file,
            line,
            suggested_code,
            description,
        }): Parameters<PostCodeSuggestionParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        provider
            .post_code_suggestion(&file, line, &suggested_code, &description)
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok("代码建议发布成功，PR 作者可以直接接受并应用此更改。".into())
    }

    #[tool(
        description = "创建批量审查，一次性提交多个行内评论。当你有多个审查发现需要发布时，优先使用此工具而非逐个调用 post_inline_comment。"
    )]
    async fn create_review(
        &self,
        Parameters(CreateReviewParams {
            url,
            body,
            event,
            comments,
        }): Parameters<CreateReviewParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let review_event = match event.as_deref() {
            Some("APPROVE") => ReviewEvent::Approve,
            Some("REQUEST_CHANGES") => ReviewEvent::RequestChanges,
            _ => ReviewEvent::Comment,
        };
        let inline_comments: Vec<InlineComment> = comments
            .into_iter()
            .map(|c| InlineComment {
                path: c.file,
                line: c.line,
                position: None,
                commit_sha: None,
                body: c.body,
                side: None,
            })
            .collect();
        provider
            .create_review_with_comments(&body, review_event, inline_comments)
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Ok("批量审查创建成功，已附带行内评论。".into())
    }

    // ── High-level AI tools ──

    #[tool(description = "AI 驱动的代码审查：分析 Bug、安全问题、性能和可维护性")]
    async fn review_pr(
        &self,
        Parameters(ReviewParams { url, max_findings }): Parameters<ReviewParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let mut config = (*self.config).clone();
        if let Some(n) = max_findings {
            config.pr_reviewer.num_max_findings = n;
        }
        crate::tools::review::run_review(
            provider.as_ref(),
            self.ai.as_ref(),
            &config,
            &self.prompts,
        )
        .await
        .map(|r| r.markdown)
        .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(description = "AI 驱动的 PR 描述生成器：生成标题、摘要和变更列表")]
    async fn describe_pr(
        &self,
        Parameters(PrUrlParams { url }): Parameters<PrUrlParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        crate::tools::describe::run_describe(
            provider.as_ref(),
            self.ai.as_ref(),
            &self.config,
            &self.prompts,
        )
        .await
        .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(description = "AI 驱动的代码改进建议，包含修改前后的代码对比")]
    async fn improve_code(
        &self,
        Parameters(ImproveParams {
            url,
            num_suggestions,
        }): Parameters<ImproveParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let mut config = (*self.config).clone();
        if let Some(n) = num_suggestions {
            config.pr_code_suggestions.num_code_suggestions_per_chunk = n;
        }
        crate::tools::improve::run_improve(
            provider.as_ref(),
            self.ai.as_ref(),
            &config,
            &self.prompts,
        )
        .await
        .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(description = "关于 Pull Request 代码的提问，获取 AI 驱动的回答")]
    async fn ask_question(
        &self,
        Parameters(AskParams { url, question }): Parameters<AskParams>,
    ) -> Result<String, McpError> {
        let provider = create_provider(&url, &self.config)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        crate::tools::ask::run_ask(
            provider.as_ref(),
            self.ai.as_ref(),
            &self.config,
            &self.prompts,
            &question,
        )
        .await
        .map_err(|e| McpError::internal_error(e.to_string(), None))
    }
}

// ─── ServerHandler ──────────────────────────────────────────────────

#[tool_handler]
impl ServerHandler for XReviewServer {
    fn get_info(&self) -> ServerInfo {
        let mut info = ServerInfo::default();
        info.capabilities = ServerCapabilities::builder().enable_tools().build();
        info.instructions = Some(
            "X-Review：AI 驱动的 PR 代码审查 MCP 服务器。支持 GitHub、Gitee 和 Gitea。\n\
             使用底层工具（fetch_pr、fetch_pr_diff）读取 PR 数据，\n\
             或使用高层工具（review_pr、describe_pr、improve_code、ask_question）进行 AI 分析。\n\n\
             ## 审查最佳实践\n\
             在审查 PR 时：\n\
             - 优先使用 `readfile` 工具读取变更文件和相关上下文文件。**高效读取**：diff 中已包含行号范围，使用 `offset` 和 `limit` 参数只读取变更附近的代码（如变更在第 50-80 行，用 `offset=40, limit=60` 读取前后各 10 行上下文）。只有需要理解整体结构时才读取整个文件。大文件（>200 行）不要一次读完，按行号范围分段读取。\n\
             - `readfile` 读取的是本地 git 缓存中的代码，速度快且无 API 限制，可反复读取不同文件和不同行范围。\n\
             - 不仅要读取 diff 中直接修改的文件，还要读取被调用、被引用的相关文件以理解变更的影响范围。\n\
             - 使用 `post_inline_comment` 对具体代码行发表行内评论。\n\
             - 使用 `post_code_suggestion` 建议具体的代码修改，PR 作者可以直接接受并应用。优先使用此工具而非纯文字描述修改。\n\
             - 使用 `create_review` 批量提交多个行内评论。\n\
             - 引用代码问题时务必包含文件路径和行号。\n\
             - 所有评论和建议必须使用中文。\n\
             - 对于 Gitee PR，`post_code_suggestion` 会创建带有接受/应用按钮的可操作建议。"
                .into(),
        );
        info
    }
}
