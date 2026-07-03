use crate::api::AppState;
use log_search_core::{config::AppConfig, index::LogSearchIndex};
use std::{path::PathBuf, sync::Arc};

pub fn build_app_state(config: Arc<AppConfig>, index: Arc<LogSearchIndex>) -> AppState {
    build_app_state_with_config_path(config, index, PathBuf::from("config.toml"))
}

pub fn build_app_state_with_config_path(
    config: Arc<AppConfig>,
    index: Arc<LogSearchIndex>,
    config_path: PathBuf,
) -> AppState {
    let state = AppState::with_config_path(config, index, config_path);
    if let Ok(app) = state.app() {
        app.start_background_indexing();
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use log_search_core::config::{AppConfig, IndexConfig, LogFileConfig, ServerConfig};
    use std::{path::PathBuf, time::Instant};

    #[tokio::test]
    async fn build_app_state_starts_bounded_metadata_preheat() {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("large.log");
        let index_dir = dir.path().join("index");
        let line = format!("{}\n", "x".repeat(8_192));
        std::fs::write(&log_path, line.repeat(20_000)).unwrap();

        let config = Arc::new(AppConfig {
            server: ServerConfig {
                addr: "127.0.0.1:0".to_string(),
                auth: None,
            },
            index: IndexConfig {
                dir: index_dir.clone(),
            },
            files: vec![LogFileConfig {
                id: "large".to_string(),
                path: PathBuf::from(&log_path),
            }],
            directories: Vec::new(),
        });
        let index = Arc::new(LogSearchIndex::open_or_create(&index_dir).unwrap());

        let started = Instant::now();
        let _state = build_app_state(config, index.clone());

        assert!(
            started.elapsed().as_millis() < 200,
            "startup should not wait for large log indexing"
        );

        for _ in 0..20 {
            if !index.status_snapshot().is_empty() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("startup should schedule metadata preheat in the background");
    }
}
