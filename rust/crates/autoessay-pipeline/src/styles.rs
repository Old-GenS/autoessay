//! Style profile loading — delegated to autoessay-core.
//!
//! Thin wrappers so the CLI and phases can resolve profiles without importing
//! autoessay-core directly, and so the CLI's error type stays PipelineError.

use std::path::Path;

use crate::domains::StyleProfile;
use crate::error::{PipelineError, PipelineResult};

/// Load a style profile by name (disk copy preferred, then bundled).
pub fn load_profile(name: &str, styles_dir: Option<&Path>) -> PipelineResult<StyleProfile> {
    autoessay_core::load_profile(name, styles_dir)
        .map_err(|e| PipelineError::profile_not_found(format!("{name}: {e}")))
}

/// List available profile names, sorted.
pub fn list_profiles(styles_dir: Option<&Path>) -> Vec<String> {
    autoessay_core::style::list_profiles(styles_dir)
}
