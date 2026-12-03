use crate::auth::PnSession;
use crate::config::USER_AGENT;
use crate::panel::PanelSession;
use std::collections::HashMap;
use tokio::sync::{mpsc, Mutex};

pub struct AppState {
    pub http: reqwest::Client,
    pub pn: Mutex<Option<PnSession>>,
    pub login_lock: Mutex<()>,
    pub panel: Mutex<Option<PanelSession>>,
    pub panel_lock: Mutex<()>,
    /// Open live consoles, keyed by panel server identifier.
    pub consoles: std::sync::Mutex<HashMap<String, mpsc::UnboundedSender<String>>>,
    /// Generation counter for the Microsoft sign-in poller (bumped to cancel).
    pub msa_gen: std::sync::atomic::AtomicU64,
}

impl AppState {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .gzip(true)
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .expect("http client");
        Self {
            http,
            pn: Mutex::new(None),
            login_lock: Mutex::new(()),
            panel: Mutex::new(None),
            panel_lock: Mutex::new(()),
            consoles: Default::default(),
            msa_gen: Default::default(),
        }
    }
}
