use crate::error::{Result, XReviewError};
use crate::extras;
use handlebars::Handlebars;
use serde::Serialize;
use std::collections::HashMap;

const REVIEW_SYSTEM: &str = include_str!("templates/pr_review_system.hbs");
const REVIEW_USER: &str = include_str!("templates/pr_review_user.hbs");
const DESCRIPTION_SYSTEM: &str = include_str!("templates/pr_description_system.hbs");
const DESCRIPTION_USER: &str = include_str!("templates/pr_description_user.hbs");
const IMPROVE_SYSTEM: &str = include_str!("templates/pr_improve_system.hbs");
const IMPROVE_USER: &str = include_str!("templates/pr_improve_user.hbs");
const ASK_SYSTEM: &str = include_str!("templates/pr_ask_system.hbs");
const ASK_USER: &str = include_str!("templates/pr_ask_user.hbs");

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

        // Load extras templates from review-extras directory
        if let Some(dir) = extras::resolve_extras_dir() {
            eprintln!("  加载 extras 目录: {}", dir.display());
            let scanned = extras::scan_extras(&dir);
            for extra in &scanned {
                let template_name = format!("extra_{}_review_extra", extra.name);
                hb.register_template_string(&template_name, &extra.template)
                    .map_err(|e| {
                        XReviewError::Template(format!("extra {}: {e}", extra.name))
                    })?;
            }
        }

        Ok(Self { hb })
    }

    pub fn render(&self, template: &str, data: &impl Serialize) -> Result<String> {
        self.hb
            .render(template, data)
            .map_err(|e| XReviewError::Template(format!("Render '{template}': {e}")))
    }

    /// Render matched extras' review prompts.
    pub fn render_extras_review_extra(
        &self,
        matched_extra_names: &[String],
        ctx: &PromptContext,
    ) -> Result<String> {
        let mut parts = Vec::new();
        for name in matched_extra_names {
            let template_name = format!("extra_{name}_review_extra");
            if self.hb.has_template(&template_name) {
                match self.render(&template_name, ctx) {
                    Ok(rendered) if !rendered.is_empty() => {
                        parts.push(rendered);
                    }
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("  警告：渲染 extra '{name}' 失败: {e}");
                    }
                }
            } else {
                eprintln!("  警告：extra '{name}' 模板未找到");
            }
        }
        Ok(parts.join("\n\n---\n\n"))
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
    /// Pre-rendered extras review content (concatenation of all matched extras).
    pub project_review_extra: String,
    /// Absolute path to the review-extras directory (for readfile access).
    pub extras_dir: String,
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
