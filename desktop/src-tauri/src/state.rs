use log_search_core::{app::LogSearchApp, config::AppConfig, index::LogSearchIndex};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub struct DesktopState {
    app: Mutex<Option<LogSearchApp>>,
}

impl DesktopState {
    pub fn app(&self, data_dir: PathBuf) -> anyhow::Result<LogSearchApp> {
        let mut guard = self.app.lock().expect("desktop app state lock poisoned");
        if let Some(app) = guard.as_ref() {
            return Ok(app.clone());
        }

        let config_path = desktop_config_path(&data_dir);
        let config = if config_path.exists() {
            AppConfig::load(&config_path)?
        } else {
            let config = AppConfig::desktop_default(data_dir.join("indexes/default"));
            config.save(&config_path)?;
            config
        };
        let config = Arc::new(config);
        let index = Arc::new(LogSearchIndex::open_or_create(&config.index.dir)?);
        let app = LogSearchApp::new(config, index);
        *guard = Some(app.clone());
        Ok(app)
    }

    pub fn reset(&self) {
        let mut guard = self.app.lock().expect("desktop app state lock poisoned");
        *guard = None;
    }
}

pub fn desktop_config_path(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("config.toml")
}
