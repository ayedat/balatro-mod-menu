//! Core logic for the mod manager. Nothing in here depends on Tauri, so it can
//! be tested on its own and reused by the index builder.

pub mod bulk;
pub mod changelog;
pub mod config;
pub mod diagnostics;
pub mod error;
pub mod game;
pub mod github;
pub mod index;
pub mod install;
pub mod lovely;
pub mod luatable;
pub mod manifest;
pub mod model;
pub mod modpack;
pub mod saves;
pub mod snapshot;

pub use error::{Error, Result};

/// Shared HTTP client with a sane user agent.
pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("balatro-mod-menu/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("http client")
}
