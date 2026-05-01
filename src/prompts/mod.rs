use crate::error::{Result, XReviewError};
use handlebars::Handlebars;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

const REVIEW_SYSTEM: &str = include_str!("templates/pr_review_system.hbs");
const REVIEW_USER: &str = include_str!("templates/pr_review_user.hbs");
const DESCRIPTION_SYSTEM: &str = include_str!("templates/pr_description_system.hbs");
const DESCRIPTION_USER: &str = include_str!("templates/pr_description_user.hbs");
const IMPROVE_SYSTEM: &str = include_str!("templates/pr_improve_system.hbs");
const IMPROVE_USER: &str = include_str!("templates/pr_improve_user.hbs");
const ASK_SYSTEM: &str = include_str!("templates/pr_ask_system.hbs");
const ASK_USER: &str = include_str!("templates/pr_ask_user.hbs");

/// Resolve the review profiles directory:
/// 1. `X_REVIEW_PROFILES_DIR` env var if set
/// 2. `{cwd}/review-profiles/` if it exists
/// 3. None
pub fn resolve_projects_dir() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("X_REVIEW_PROFILES_DIR") {
        let p = std::path::PathBuf::from(dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    let cwd = std::env::current_dir().ok()?;
    let default = cwd.join("review-profiles");
    if default.is_dir() {
        return Some(default);
    }
    None
}

/// Load all `pr_review_extra.hbs` from a projects directory.
/// Directory structure: `{projects_dir}/{owner}--{repo}/pr_review_extra.hbs`
fn load_external_projects(dir: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        let tmpl_path = path.join("pr_review_extra.hbs");
        if let Ok(content) = std::fs::read_to_string(&tmpl_path) {
            map.insert(name, content);
        }
    }
    map
}

pub struct PromptManager {
    hb: Handlebars<'static>,
}

impl PromptManager {
    pub fn new() -> Result<Self> {
        let mut hb = Handlebars::new();
        hb.set_strict_mode(false);
        hb.register_template_string("review_system", REVIEW_SYSTEM)
            .map_err(|e| XReviewError::Template(format!("review_system: {e}")))?;
        hb.register_template_string("review_user", REVIEW_USER)
            .map_err(|e| XReviewError::Template(format!("review_user: {e}")))?;
        hb.register_template_string("description_system", DESCRIPTION_SYSTEM)
            .map_err(|e| XReviewError::Template(format!("description_system: {e}")))?;
        hb.register_template_string("description_user", DESCRIPTION_USER)
            .map_err(|e| XReviewError::Template(format!("description_user: {e}")))?;
        hb.register_template_string("improve_system", IMPROVE_SYSTEM)
            .map_err(|e| XReviewError::Template(format!("improve_system: {e}")))?;
        hb.register_template_string("improve_user", IMPROVE_USER)
            .map_err(|e| XReviewError::Template(format!("improve_user: {e}")))?;
        hb.register_template_string("ask_system", ASK_SYSTEM)
            .map_err(|e| XReviewError::Template(format!("ask_system: {e}")))?;
        hb.register_template_string("ask_user", ASK_USER)
            .map_err(|e| XReviewError::Template(format!("ask_user: {e}")))?;

        // Load project templates from external projects directory
        if let Some(dir) = resolve_projects_dir() {
            eprintln!("  加载项目模板目录: {}", dir.display());
            for (name, tmpl) in load_external_projects(&dir) {
                let template_name = format!("project_{name}_review_extra");
                hb.register_template_string(&template_name, tmpl)
                    .map_err(|e| XReviewError::Template(format!("project {name}: {e}")))?;
            }
        }

        Ok(Self { hb })
    }

    pub fn render(&self, template: &str, data: &impl Serialize) -> Result<String> {
        self.hb
            .render(template, data)
            .map_err(|e| XReviewError::Template(format!("Render '{template}': {e}")))
    }

    /// Render a project-specific review extra prompt.
    /// Returns empty string if no project template matches.
    pub fn render_project_review_extra(
        &self,
        repo_full_name: &str,
        ctx: &PromptContext,
    ) -> Result<String> {
        let key = repo_full_name.replace('/', "--");
        let template_name = format!("project_{key}_review_extra");
        if self.hb.has_template(&template_name) {
            self.render(&template_name, ctx)
        } else {
            Ok(String::new())
        }
    }

    pub fn review_prompts(&self, ctx: &PromptContext) -> Result<(String, String)> {
        let system = self.render("review_system", &ctx)?;
        let user = self.render("review_user", &ctx)?;
        Ok((system, user))
    }

    pub fn description_prompts(&self, ctx: &PromptContext) -> Result<(String, String)> {
        let system = self.render("description_system", &ctx)?;
        let user = self.render("description_user", &ctx)?;
        Ok((system, user))
    }

    pub fn improve_prompts(&self, ctx: &PromptContext) -> Result<(String, String)> {
        let system = self.render("improve_system", &ctx)?;
        let user = self.render("improve_user", &ctx)?;
        Ok((system, user))
    }

    pub fn ask_prompts(&self, ctx: &PromptContext) -> Result<(String, String)> {
        let system = self.render("ask_system", &ctx)?;
        let user = self.render("ask_user", &ctx)?;
        Ok((system, user))
    }
}

#[derive(Debug, Serialize, Default)]
pub struct PromptContext {
    pub title: String,
    pub branch: String,
    pub description: String,
    pub language: String,
    pub diff: String,
    pub num_findings: u32,
    pub num_suggestions: u32,
    pub question: String,
    pub commit_messages: Vec<String>,
    pub file_types: HashMap<String, String>,
    pub changed_files_full: Vec<FileFullContent>,
    pub cache_path: String,
    pub changed_file_list: Vec<ChangedFileEntry>,
    pub linux_source_path: String,
    /// Pre-rendered project-specific review extra content.
    /// Empty string when no project template matches.
    pub project_review_extra: String,
    /// Absolute path to the review-profiles directory (for readfile access).
    pub profiles_dir: String,
}

#[derive(Debug, Serialize)]
pub struct ChangedFileEntry {
    pub path: String,
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Serialize)]
pub struct FileFullContent {
    pub path: String,
    pub content: String,
}
