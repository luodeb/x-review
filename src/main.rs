use clap::{Parser, Subcommand};
use std::path::PathBuf;

mod ai_handler;
mod config;
mod error;
mod extras;
mod git_cache;
mod git_provider;
mod prompts;
mod server;
mod tools;

#[derive(Parser)]
#[command(
    name = "x-review",
    version,
    about = "AI-powered PR review tool (GitHub, Gitee, Gitea)"
)]
struct Cli {
    /// Path to configuration file
    #[arg(long, default_value = "settings/configuration.toml")]
    config: PathBuf,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Review a pull request
    Review {
        /// PR URL (e.g. https://gitee.com/owner/repo/pull/123)
        #[arg(long)]
        pr: String,

        /// Maximum number of findings
        #[arg(long)]
        max_findings: Option<u32>,

        /// Post the review as a comment on the PR
        #[arg(long)]
        post: bool,
    },

    /// Generate PR description
    Describe {
        /// PR URL
        #[arg(long)]
        pr: String,

        /// Apply the generated description to the PR
        #[arg(long)]
        apply: bool,
    },

    /// Suggest code improvements
    Improve {
        /// PR URL
        #[arg(long)]
        pr: String,

        /// Number of suggestions
        #[arg(long)]
        num_suggestions: Option<u32>,
    },

    /// Ask a question about a PR
    Ask {
        /// PR URL
        #[arg(long)]
        pr: String,

        /// The question to ask
        #[arg(long)]
        question: String,
    },

    /// Initialize review-extras with default templates
    Init,

    /// Start as MCP server
    Serve {
        /// Transport mode: stdio or http
        #[arg(long, default_value = "stdio")]
        transport: String,

        /// HTTP server host
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// HTTP server port
        #[arg(long, default_value_t = 8000)]
        port: u16,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    let app_config = config::AppConfig::load(&cli.config)?;

    match cli.command {
        // ── CLI direct commands ──
        Some(Commands::Review {
            pr,
            max_findings,
            post,
        }) => {
            let provider = git_provider::create_provider(&pr, &app_config)?;
            let ai = ai_handler::openai_handler::OpenAiHandler::new(&app_config.ai)?;
            let prompts = prompts::PromptManager::new()?;

            let mut config = app_config;
            if let Some(n) = max_findings {
                config.pr_reviewer.num_max_findings = n;
            }

            eprintln!("Reviewing PR: {pr} ...");
            let result =
                tools::review::run_review(provider.as_ref(), &ai, &config, &prompts).await?;

            if post {
                // Post as inline comments on specific code lines
                let diff_files = provider.get_diff_files().await?;
                if result.findings.is_empty() {
                    // No structured findings — post whole review as a single comment
                    provider.post_comment(&result.markdown).await?;
                    eprintln!("Review posted as comment (no inline findings).");
                } else {
                    // Post overall summary as a PR comment
                    let score_line = result
                        .markdown
                        .lines()
                        .take_while(|l| !l.starts_with("### "))
                        .collect::<Vec<_>>()
                        .join("\n");
                    provider.post_comment(&score_line).await?;
                    eprintln!(
                        "Summary posted. Posting {} inline comments...",
                        result.findings.len()
                    );
                    tools::review::post_review_inline(provider.as_ref(), &result, &diff_files)
                        .await?;
                    eprintln!("Review posted.");
                }
            }
            println!("{}", result.markdown);
        }

        Some(Commands::Describe { pr, apply }) => {
            let provider = git_provider::create_provider(&pr, &app_config)?;
            let ai = ai_handler::openai_handler::OpenAiHandler::new(&app_config.ai)?;
            let prompts = prompts::PromptManager::new()?;

            eprintln!("Generating description for PR: {pr} ...");
            let result =
                tools::describe::run_describe(provider.as_ref(), &ai, &app_config, &prompts)
                    .await?;

            if apply {
                // Parse YAML to extract title and body
                if let Ok(val) =
                    serde_yaml::from_str::<serde_yaml::Value>(extract_yaml_or_raw(&result))
                {
                    let desc = &val["pr_description"];
                    let title = desc["title"].as_str();
                    let body = desc.get("summary").and_then(|s| s.as_str()).map(|s| {
                        let mut md = s.to_string();
                        if let Some(changes) = desc["changes"].as_sequence() {
                            md.push_str("\n\n## Changes\n");
                            for c in changes {
                                if let Some(cs) = c.as_str() {
                                    md.push_str(&format!("- {cs}\n"));
                                }
                            }
                        }
                        md
                    });
                    provider.update_description(title, body.as_deref()).await?;
                    eprintln!("Description applied to PR.");
                }
            }
            println!("{result}");
        }

        Some(Commands::Improve {
            pr,
            num_suggestions,
        }) => {
            let provider = git_provider::create_provider(&pr, &app_config)?;
            let ai = ai_handler::openai_handler::OpenAiHandler::new(&app_config.ai)?;
            let prompts = prompts::PromptManager::new()?;

            let mut config = app_config;
            if let Some(n) = num_suggestions {
                config.pr_code_suggestions.num_code_suggestions_per_chunk = n;
            }

            eprintln!("Analyzing PR for improvements: {pr} ...");
            let result =
                tools::improve::run_improve(provider.as_ref(), &ai, &config, &prompts).await?;
            println!("{result}");
        }

        Some(Commands::Ask { pr, question }) => {
            let provider = git_provider::create_provider(&pr, &app_config)?;
            let ai = ai_handler::openai_handler::OpenAiHandler::new(&app_config.ai)?;
            let prompts = prompts::PromptManager::new()?;

            eprintln!("Asking about PR: {pr} ...");
            let result =
                tools::ask::run_ask(provider.as_ref(), &ai, &app_config, &prompts, &question)
                    .await?;
            println!("{result}");
        }

        Some(Commands::Init) => {
            init_extras()?;
        }

        // ── MCP server mode ──
        Some(Commands::Serve {
            transport,
            host,
            port,
        }) => {
            run_mcp_server(app_config, transport, host, port).await?;
        }

        None => {
            anyhow::bail!(
                "No command specified. Use:\n  \
                 x-review init                 # Initialize review-extras\n  \
                 x-review review --pr <URL>   # Review a PR\n  \
                 x-review describe --pr <URL> # Generate description\n  \
                 x-review improve --pr <URL>  # Suggest improvements\n  \
                 x-review ask --pr <URL> --question <Q>  # Ask about PR\n  \
                 x-review serve               # Start MCP server"
            );
        }
    }

    Ok(())
}

fn extract_yaml_or_raw(text: &str) -> &str {
    if let Some(start) = text.find("```yaml") {
        let content_start = start + 7;
        if let Some(end) = text[content_start..].find("```") {
            return &text[content_start..content_start + end];
        }
    }
    text
}

async fn run_mcp_server(
    app_config: config::AppConfig,
    transport: String,
    host: String,
    port: u16,
) -> anyhow::Result<()> {
    use rmcp::ServiceExt;

    let xreview = server::XReviewServer::new(app_config)?;

    match transport.as_str() {
        "stdio" => {
            eprintln!("Starting x-review MCP server (stdio transport)");
            let service = xreview.serve(rmcp::transport::stdio()).await?;
            service.waiting().await?;
        }
        "http" => {
            use rmcp::transport::streamable_http_server::{
                StreamableHttpService, session::local::LocalSessionManager,
            };

            let addr = format!("{host}:{port}");
            eprintln!("Starting x-review MCP server (HTTP) at http://{addr}/mcp");

            let service = StreamableHttpService::new(
                move || Ok(xreview.clone()),
                LocalSessionManager::default().into(),
                Default::default(),
            );

            let app = axum::Router::new().nest_service("/mcp", service);
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    tokio::signal::ctrl_c().await.unwrap();
                    eprintln!("Shutting down...");
                })
                .await?;
        }
        other => {
            anyhow::bail!("Unknown transport: {other}. Use 'stdio' or 'http'");
        }
    }

    Ok(())
}

include!(concat!(env!("OUT_DIR"), "/default_extras.rs"));

fn init_extras() -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let extras_dir = cwd.join("review-extras");

    for extra in DEFAULT_EXTRAS.iter() {
        let target = extras_dir.join(extra.name);
        if target.is_dir() {
            println!("review-extras/{} already exists, skipping.", extra.name);
            continue;
        }
        std::fs::create_dir_all(&target)?;
        for (filename, content) in extra.files {
            std::fs::write(target.join(filename), content)?;
        }
        println!("Created review-extras/{}/", extra.name);
    }

    println!("Done. Run `x-review review --pr <URL>` to start.");
    Ok(())
}
