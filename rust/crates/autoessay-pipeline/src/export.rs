//! Exporting a finished essay: Markdown as written, or a standalone HTML page
//! with simple typography (which also prints cleanly to PDF).

use std::path::Path;

use pulldown_cmark::{html, Options, Parser};
use serde::{Deserialize, Serialize};

use crate::error::{PipelineError, PipelineResult};

/// Export formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    /// essay.md as is.
    Markdown,
    /// A standalone HTML page.
    Html,
}

/// Render markdown to an HTML fragment. Raw HTML in the markdown is escaped,
/// so model output can never inject markup or scripts into the page.
pub fn markdown_to_html(markdown: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let parser = Parser::new_ext(markdown, options).map(|event| match event {
        pulldown_cmark::Event::Html(raw) | pulldown_cmark::Event::InlineHtml(raw) => {
            pulldown_cmark::Event::Text(raw)
        }
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A complete HTML document for an essay.
pub fn essay_html(markdown: &str) -> String {
    let title = markdown
        .lines()
        .find_map(|l| l.strip_prefix("# "))
        .unwrap_or("Essay")
        .trim();
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
  body {{ max-width: 42rem; margin: 3rem auto; padding: 0 1.25rem; font: 18px/1.65 Georgia, "Times New Roman", serif; color: #1f2328; }}
  h1 {{ font-size: 2rem; line-height: 1.2; margin-bottom: 2rem; }}
  h2 {{ font-size: 1.35rem; margin-top: 2.5rem; }}
  blockquote {{ margin: 1.5rem 0; padding-left: 1rem; border-left: 3px solid #d0d7de; color: #57606a; }}
  a {{ color: #0969da; }}
  @media print {{ body {{ margin: 0; max-width: none; }} a {{ color: inherit; }} }}
</style>
</head>
<body>
{body}</body>
</html>
"#,
        title = escape(title),
        body = markdown_to_html(markdown)
    )
}

/// Write a project's essay to `dest` in the given format.
pub fn export_essay(project_dir: &Path, format: ExportFormat, dest: &Path) -> PipelineResult<()> {
    let essay_path = project_dir.join("essay.md");
    let markdown = std::fs::read_to_string(&essay_path).map_err(|e| {
        PipelineError::project(format!(
            "this project has no essay.md yet ({}): {e}",
            essay_path.display()
        ))
    })?;
    let contents = match format {
        ExportFormat::Markdown => markdown,
        ExportFormat::Html => essay_html(&markdown),
    };
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(dest, contents)?;
    Ok(())
}
