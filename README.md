# X-Review

AI 驱动的 PR 代码审查工具，支持 GitHub、Gitee、Gitea 平台。可作为 CLI 工具直接使用，也可作为 MCP 服务器接入 AI 编辑器（Cursor、Claude Desktop 等）。

## 快速开始

### 1. 配置

```bash
cp .env.example .env
# 编辑 .env，填入 AI API Key 和 Git 平台 Token
```

**必要配置**（`.env` 文件）：

| 变量 | 说明 |
|------|------|
| `X_REVIEW_AI_API_KEY` | AI API 密钥 |
| `X_REVIEW_AI_BASE_URL` | AI API 地址（支持 DeepSeek、OpenAI 等兼容接口） |
| `X_REVIEW_AI_MODEL` | 模型名称（通过 `settings/configuration.toml` 配置） |
| `X_REVIEW_GITEE_TOKEN` | Gitee 个人访问令牌 |
| `X_REVIEW_GITHUB_TOKEN` | GitHub 个人访问令牌 |
| `X_REVIEW_GITEA_TOKEN` | Gitea 个人访问令牌 |

### 2. 构建

```bash
cargo build --release
```

### 3. 使用

**CLI 审查 PR：**

```bash
# 审查并输出到终端
cargo run -- review --pr "https://gitee.com/openkylin/x-kernel/pulls/185"

# 审查并发布评论到 PR
cargo run -- review --pr "https://gitee.com/openkylin/x-kernel/pulls/185" --post

# 限制最大发现数
cargo run -- review --pr "https://github.com/owner/repo/pull/123" --max-findings 5 --post
```

**其他命令：**

```bash
# 生成 PR 描述
cargo run -- describe --pr "https://gitee.com/owner/repo/pulls/123"

# 代码改进建议
cargo run -- improve --pr "https://gitee.com/owner/repo/pulls/123"

# 对 PR 提问
cargo run -- ask --pr "https://gitee.com/owner/repo/pulls/123" --question "这个改动的性能影响是什么？"

# 启动 MCP 服务器（stdio 模式）
cargo run -- serve

# 启动 MCP 服务器（HTTP 模式）
cargo run -- serve --transport http --port 8000
```

## MCP 工具

作为 MCP 服务器运行时，提供以下工具供 AI 调用：

### 数据获取

| 工具 | 说明 |
|------|------|
| `fetch_pr` | 获取 PR 元数据 |
| `fetch_pr_diff` | 获取完整 diff |
| `fetch_pr_files` | 列出变更文件 |
| `fetch_pr_comments` | 获取所有评论 |
| `fetch_file_content` | 通过 API 读取文件内容 |
| `get_pr_languages` | 检测编程语言 |
| `readfile` | 读取本地文件（从 git 缓存，速度快） |

### 评论与审查

| 工具 | 说明 |
|------|------|
| `post_comment` | 发表 PR 评论 |
| `post_inline_comment` | 在指定行发表行内评论 |
| `post_code_suggestion` | 发布可接受的代码建议 |
| `create_review` | 批量提交审查（含多个行内评论） |
| `update_pr_description` | 更新 PR 标题/描述 |
| `add_labels` | 添加标签 |

### AI 高级功能

| 工具 | 说明 |
|------|------|
| `review_pr` | AI 驱动的代码审查 |
| `describe_pr` | AI 生成 PR 描述 |
| `improve_code` | AI 代码改进建议 |
| `ask_question` | AI 问答 |

## 项目审查配置（Review Profiles）

为不同项目定制审查规则。在 `review-profiles/` 目录下按项目创建子目录：

```
review-profiles/
  openkylin--x-kernel/         # 对应 openkylin/x-kernel 项目
    pr_review_extra.hbs         # 项目专属审查 prompt（Handlebars 模板）
    env                         # 环境变量配置
```

**`env` 文件** — 定义项目专属变量：

```bash
# Linux 源码路径（相对或绝对路径）
# 如果路径不存在，首次审查时会自动下载解压到此位置
LINUX_SOURCE_PATH=.x-review-cache/linux-7.0
```

**`pr_review_extra.hbs`** — 审查时会注入到 prompt 中，可引用 PromptContext 的所有变量（如 `{{linux_source_path}}`、`{{cache_path}}`）。

新增项目只需建目录 + 放文件，无需改代码。目录命名规则：`{owner}--{repo}`（`/` 替换为 `--`）。

## 环境变量

| 变量 | 默认值 | 说明 |
|------|--------|------|
| `X_REVIEW_CACHE_DIR` | `.x-review-cache/` | Git 仓库缓存目录 |
| `X_REVIEW_PROFILES_DIR` | `review-profiles/` | 项目审查配置目录 |
| `X_REVIEW_LINUX_SOURCE_URL` | 清华镜像 linux-7.0 | Linux 源码下载地址 |

## 缓存目录

首次审查 PR 时会自动克隆项目代码到本地缓存：

```
.x-review-cache/
  openkylin--x-kernel/     # 项目代码（切换到 PR 分支）
  linux-7.0/               # Linux 内核源码（由 profile env 配置路径）
  linux-7.0.tar.xz         # 下载缓存（复用，不重复下载）
```

- 后续审查自动 fetch 更新，不重复克隆
- PR 来自 fork 时自动添加 fork remote
- 支持 `X_REVIEW_CACHE_DIR` 自定义位置
```
