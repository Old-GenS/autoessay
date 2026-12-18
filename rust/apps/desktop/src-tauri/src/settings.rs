//! App settings, kept as JSON in the app's config folder
//! (`%APPDATA%\com.autoessay.desktop\settings.json` on Windows).

use std::path::{Path, PathBuf};

use autoessay_pipeline::preflight::{MAX_CYCLES, MAX_WORDS, MIN_WORDS};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Defaults for the New essay form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunDefaults {
    pub profile: String,
    pub audience: u8,
    pub target_words: u32,
    pub max_cycles: u32,
    pub verify_sources: bool,
    pub outline_review: bool,
    pub double_judge: bool,
}

impl Default for RunDefaults {
    fn default() -> Self {
        RunDefaults {
            profile: "magazine".into(),
            audience: 3,
            target_words: 1500,
            max_cycles: 3,
            verify_sources: true,
            outline_review: true,
            double_judge: false,
        }
    }
}

/// Everything the Settings screen edits. The API key is not here: it lives
/// in Credential Manager.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Where projects are written. `None` means `Documents\autoessay`.
    pub projects_dir: Option<String>,
    /// Writer model (drafting, revision). `None` uses providers.yaml.
    pub writer_model: Option<String>,
    /// Editor model (research, outline, evaluation). `None` uses providers.yaml.
    pub editor_model: Option<String>,
    /// Second judge model. `None` uses providers.yaml.
    pub judge_model: Option<String>,
    /// Contact email for polite Crossref lookups.
    pub crossref_email: Option<String>,
    /// New essay defaults.
    pub defaults: RunDefaults,
    /// Run against a built-in demo model instead of OpenRouter (no key, no cost).
    pub demo_mode: bool,
}

fn blank_to_none(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Settings {
    /// Trim text fields and check ranges before saving.
    pub fn normalized(self) -> AppResult<Settings> {
        let settings = Settings {
            projects_dir: blank_to_none(self.projects_dir),
            writer_model: blank_to_none(self.writer_model),
            editor_model: blank_to_none(self.editor_model),
            judge_model: blank_to_none(self.judge_model),
            crossref_email: blank_to_none(self.crossref_email),
            defaults: self.defaults,
            demo_mode: self.demo_mode,
        };
        let d = &settings.defaults;
        if !(1..=5).contains(&d.audience) {
            return Err(AppError::invalid(
                "Audience must be 1 to 5.",
                Some("audience"),
            ));
        }
        if !(MIN_WORDS..=MAX_WORDS).contains(&d.target_words) {
            return Err(AppError::invalid(
                format!("Target words must be {MIN_WORDS} to {MAX_WORDS}."),
                Some("target_words"),
            ));
        }
        if !(1..=MAX_CYCLES).contains(&d.max_cycles) {
            return Err(AppError::invalid(
                format!("Max cycles must be 1 to {MAX_CYCLES}."),
                Some("max_cycles"),
            ));
        }
        if let (Some(writer), Some(editor)) = (&settings.writer_model, &settings.editor_model) {
            if writer == editor {
                return Err(AppError::invalid(
                    "The writer and editor must be different models, so no model scores its own writing.",
                    Some("editor_model"),
                ));
            }
        }
        if let Some(email) = &settings.crossref_email {
            if !email.contains('@') || email.contains(char::is_whitespace) {
                return Err(AppError::invalid(
                    "That doesn't look like an email address.",
                    Some("crossref_email"),
                ));
            }
        }
        Ok(settings)
    }

    /// The folder new projects go in.
    pub fn projects_root(&self) -> PathBuf {
        match &self.projects_dir {
            Some(dir) => PathBuf::from(dir),
            None => default_projects_dir(),
        }
    }
}

/// `Documents\autoessay`, or `~/autoessay` when there is no Documents folder.
pub fn default_projects_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("autoessay")
}

/// Read settings, falling back to defaults when the file is missing or broken.
pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Write settings atomically (temp file, then rename).
pub fn save(path: &Path, settings: &Settings) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| AppError::io(Some(parent), e))?;
    }
    let text =
        serde_json::to_string_pretty(settings).map_err(|e| AppError::internal(e.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| AppError::io(Some(&tmp), e))?;
    std::fs::rename(&tmp, path).map_err(|e| AppError::io(Some(path), e))?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_defaults() {
        let dir = std::env::temp_dir().join(format!("autoessay-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(load(&path), Settings::default());
        let settings = Settings {
            writer_model: Some("a/writer".into()),
            demo_mode: true,
            ..Settings::default()
        };
        assert!(save(&path, &settings).is_ok());
        assert_eq!(load(&path), settings);
        // A file from an older version with missing fields still loads.
        assert!(std::fs::write(&path, r#"{"demo_mode": true}"#).is_ok());
        assert!(load(&path).demo_mode);
        assert_eq!(load(&path).defaults, RunDefaults::default());
        // A broken file falls back to defaults.
        assert!(std::fs::write(&path, "{not json").is_ok());
        assert_eq!(load(&path), Settings::default());
    }

    #[test]
    fn normalizing_trims_and_checks() {
        let ok = Settings {
            writer_model: Some("  a/w ".into()),
            editor_model: Some("".into()),
            ..Settings::default()
        }
        .normalized();
        assert!(
            matches!(ok, Ok(ref s) if s.writer_model.as_deref() == Some("a/w") && s.editor_model.is_none())
        );

        let same = Settings {
            writer_model: Some("x".into()),
            editor_model: Some("x".into()),
            ..Settings::default()
        }
        .normalized();
        assert!(
            matches!(same, Err(AppError::InvalidInput { field: Some(ref f), .. }) if f == "editor_model")
        );

        let mut bad = Settings::default();
        bad.defaults.target_words = 10;
        assert!(bad.normalized().is_err());
    }

    #[test]
    fn projects_root_defaults_to_documents() {
        assert!(Settings::default().projects_root().ends_with("autoessay"));
        let custom = Settings {
            projects_dir: Some("/tmp/essays".into()),
            ..Settings::default()
        };
        assert_eq!(custom.projects_root(), PathBuf::from("/tmp/essays"));
    }
}
