use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentIntegrationError {
    #[error("Agent provider '{0}' is not registered.")]
    UnknownProvider(String),

    #[error("Antigravity CLI ('agy') was not found on this system. Install 'agy' first, then sign in with 'agy login'.")]
    CliNotInstalled,

    #[error("'{0}' requires signing in via its CLI first. Run '{1}' in a terminal.")]
    NotSignedIn(String, String),

    #[error("AI and MCP integration is disabled in Ensemble Settings. Enable it first to use external agents.")]
    IntegrationDisabled,

    #[error("Failed starting agent process: {0}")]
    SpawnFailed(String),

    #[error("Agent turn was cancelled.")]
    Cancelled,

    #[error("Agent returned an error: {0}")]
    ProviderError(String),

    #[error("Failed parsing agent output: {0}")]
    ParseError(String),

    #[error("Filesystem error: {0}")]
    Io(#[from] std::io::Error),
}
