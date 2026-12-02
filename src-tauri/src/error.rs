use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Msg(String),
    #[error("You need to sign in with Planet Nation first.")]
    NotSignedIn,
    #[error("Not connected to the game panel.")]
    PanelNotConnected,
    #[error("Prism Launcher was not found. Install it or set PN_PRISM to its path.")]
    PrismMissing,
    /// The download link points at a web page rather than a file; the UI opens it in the browser.
    #[error("EXTERNAL_PAGE:{0}")]
    ExternalPage(String),
    #[error("Network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Data error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Window error: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("Archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
}

impl AppError {
    pub fn msg(s: impl Into<String>) -> Self {
        AppError::Msg(s.into())
    }
}

// Errors cross the IPC bridge as plain strings so they can be shown directly in the UI.
impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
