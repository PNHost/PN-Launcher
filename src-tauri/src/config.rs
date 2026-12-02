//! Static configuration. Nothing in this file is secret.
//!
//! The launcher is registered with Planet Nation as a **"Browser or mobile app"** (public client):
//! it gets a client ID only and authenticates with PKCE, so there is no client secret to leak.
//! Override the defaults at build time with environment variables if needed.

use std::path::PathBuf;

/// Build-time override that ignores unset *and empty* values (CI passes "" when a variable is unset).
const fn env_or(v: Option<&'static str>, default: &'static str) -> &'static str {
    match v {
        Some(s) if !s.is_empty() => s,
        _ => default,
    }
}

/// Planet Nation OIDC issuer.
pub const PN_ISSUER: &str = env_or(option_env!("PN_ISSUER"), "https://planetnation.org");

/// Public client ID from Admin dashboard → Login Apps (type: Browser or mobile app).
/// Client IDs are public by design — this is not a secret.
pub const PN_CLIENT_ID: &str = env_or(option_env!("PN_CLIENT_ID"), "pn_a0be8699339b628757cb");

/// Registered sign-in return address. A reverse-domain custom scheme is intercepted inside the
/// login window and never actually loaded, so no local web server is needed.
pub const PN_REDIRECT_URI: &str = "org.planetnation.launcher:/callback";
pub const PN_REDIRECT_SCHEME: &str = "org.planetnation.launcher";

pub const PN_SCOPES: &str = "openid profile email";

/// Planet Nation game panel (Pterodactyl-based, already uses Planet Nation SSO).
pub const PANEL_URL: &str = env_or(option_env!("PN_PANEL_URL"), "https://client.planetnation.org");

/// Prism Launcher metadata server — lists every Minecraft Java version and every loader version.
pub const PRISM_META: &str = "https://meta.prismlauncher.org/v1";

/// OS keychain service name. Only the Planet Nation refresh token is ever stored there.
pub const KEYRING_SERVICE: &str = "org.planetnation.launcher";
pub const KEYRING_USER: &str = "planetnation-refresh-token";

pub const USER_AGENT: &str = concat!("PNLauncher/", env!("CARGO_PKG_VERSION"));

/// Root folder for everything the launcher manages.
pub fn data_root() -> PathBuf {
    if let Ok(dir) = std::env::var("PN_LAUNCHER_HOME") {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PNLauncher")
}

/// Prism's data directory (passed to Prism with `-d`). Instances live in `<this>/instances`.
pub fn prism_root() -> PathBuf {
    data_root().join("prism")
}
