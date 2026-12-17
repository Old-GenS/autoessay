//! Error type for the autoessay engine.
//!
//! There is deliberately no unwrap/expect/panic! outside of tests: the whole
//! point of the Rust rewrite is to make failure paths explicit values.

/// Errors produced by the autoessay engine.
#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    /// A style profile name could not be resolved to a YAML document.
    #[error("style profile not found: {0}")]
    ProfileNotFound(String),

    /// A YAML document could not be parsed.
    #[error("failed to parse YAML: {0}")]
    Yaml(#[from] serde_yaml::Error),

    /// A JSON document could not be parsed or serialized.
    #[error("failed to parse JSON: {0}")]
    Json(#[from] serde_json::Error),

    /// An underlying filesystem operation failed.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// LLM output (or another free-form document) could not be parsed into the
    /// expected shape. Carries a human-readable explanation.
    #[error("parse error: {0}")]
    Parse(String),

    /// An LLM call failed (transport, HTTP, or provider selection).
    #[error("llm error: {0}")]
    Llm(String),

    /// Invalid user input or CLI usage.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// A project directory / state file problem.
    #[error("project error: {0}")]
    Project(String),

    /// No API key is available for any configured provider.
    #[error("no API key found: {0}")]
    MissingKey(String),

    /// The run was cancelled by the user. Files written so far are kept.
    #[error("cancelled")]
    Cancelled,
}

impl PipelineError {
    /// Convenience constructor for PipelineError::Parse.
    pub fn parse(msg: impl Into<String>) -> Self {
        PipelineError::Parse(msg.into())
    }

    /// Convenience constructor for PipelineError::ProfileNotFound.
    pub fn profile_not_found(name: impl Into<String>) -> Self {
        PipelineError::ProfileNotFound(name.into())
    }

    /// Convenience constructor for PipelineError::InvalidInput.
    pub fn invalid_input(msg: impl Into<String>) -> Self {
        PipelineError::InvalidInput(msg.into())
    }

    /// Convenience constructor for PipelineError::Project.
    pub fn project(msg: impl Into<String>) -> Self {
        PipelineError::Project(msg.into())
    }
}

/// Alias used throughout the crate.
pub type PipelineResult<T> = Result<T, PipelineError>;

/// The engine's error type under its old name, from when the pipeline lived in
/// the CLI crate. Kept so existing code keeps compiling.
pub type CliError = PipelineError;

/// Result alias under its old name.
pub type CliResult<T> = PipelineResult<T>;
