use crate::{
    config::AppConfig,
    index::{IndexStatus, LogSearchIndex},
    search::{AroundRequest, AroundResponse, SearchRequest, SearchResponse},
    tail::{TailSnapshot, initial_tail_snapshot, resolve_tail_path},
    watcher::{
        DiscoveredFile, DiscoveredFileKind, MAX_DISCOVERED_FILES, WatchService, discover_files,
        spawn_initial_indexing, watched_directories,
    },
};
use serde::Serialize;
use std::{path::PathBuf, sync::Arc, time::Instant};

#[derive(Clone)]
pub struct LogSearchApp {
    pub config: Arc<AppConfig>,
    pub index: Arc<LogSearchIndex>,
}

impl LogSearchApp {
    pub fn new(config: Arc<AppConfig>, index: Arc<LogSearchIndex>) -> Self {
        Self { config, index }
    }

    pub fn start_background_indexing(&self) {
        spawn_initial_indexing(self.config.clone(), self.index.clone());
        WatchService::new(self.config.clone(), self.index.clone()).spawn();
    }

    pub fn status(&self) -> StatusSnapshot {
        let discovered_files = discover_files(&self.config);
        let discovered_files_truncated = discovered_files.len() >= MAX_DISCOVERED_FILES;
        StatusSnapshot {
            files: self.config.files.len(),
            directories: self.config.directories.len(),
            file_sources: discovered_files.clone(),
            configured_directories: self
                .config
                .directories
                .iter()
                .map(|directory| DirectoryStatus {
                    id: directory.id.clone(),
                    path: directory.path.clone(),
                    recursive: directory.recursive,
                    include: directory.include.clone(),
                    exclude: directory.exclude.clone(),
                    exists: directory.path.exists(),
                })
                .collect(),
            discovered_files,
            discovered_files_truncated,
            index_dir: self.config.index.dir.clone(),
            watched_directories: watched_directories(&self.config).into_iter().collect(),
            indexing: self.index.status_snapshot(),
        }
    }

    pub fn search(&self, req: SearchRequest) -> anyhow::Result<SearchResponse> {
        req.validate()?;
        let started = Instant::now();
        self.refresh_index_metadata()?;
        let (hits, elapsed_ms, truncated, has_next, next_cursor) = self.index.search(&req)?;

        Ok(SearchResponse {
            total: hits.len(),
            hits,
            truncated,
            has_next,
            next_cursor,
            elapsed_ms: elapsed_ms.max(started.elapsed().as_millis()),
        })
    }

    pub fn around(&self, req: AroundRequest) -> anyhow::Result<AroundResponse> {
        req.validate()?;
        Ok(self.index.read_around(&req)?)
    }

    pub fn tail_snapshot(&self, file_id: &str, lines: usize) -> anyhow::Result<TailSnapshot> {
        let path = resolve_tail_path(&self.config, file_id)?;
        initial_tail_snapshot(&path, lines)
    }

    pub fn refresh_index_metadata(&self) -> anyhow::Result<()> {
        for file in discover_files(&self.config)
            .into_iter()
            .filter(|file| file.exists)
        {
            match file.kind {
                DiscoveredFileKind::Hot => {
                    self.index.sync_file_metadata(&file.id, &file.path)?;
                }
                DiscoveredFileKind::Gzip
                | DiscoveredFileKind::Zstd
                | DiscoveredFileKind::Bzip2
                | DiscoveredFileKind::Xz => {
                    self.index.sync_compressed_file_metadata(
                        &file.id,
                        &file.path,
                        file.kind.as_str(),
                    )?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct StatusSnapshot {
    pub files: usize,
    pub directories: usize,
    pub file_sources: Vec<DiscoveredFile>,
    pub configured_directories: Vec<DirectoryStatus>,
    pub discovered_files: Vec<DiscoveredFile>,
    pub discovered_files_truncated: bool,
    pub index_dir: PathBuf,
    pub watched_directories: Vec<PathBuf>,
    pub indexing: Vec<IndexStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DirectoryStatus {
    pub id: String,
    pub path: PathBuf,
    pub recursive: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub exists: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{IndexConfig, LogFileConfig, ServerConfig};

    #[test]
    fn app_search_refreshes_metadata_and_returns_hits_without_http() {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("app.log");
        let index_dir = dir.path().join("index");
        std::fs::write(&log_path, "alpha\nneedle line\nomega\n").unwrap();
        let config = Arc::new(AppConfig {
            server: ServerConfig {
                addr: "127.0.0.1:0".to_string(),
                auth: None,
            },
            index: IndexConfig {
                dir: index_dir.clone(),
            },
            files: vec![LogFileConfig {
                id: "app".to_string(),
                path: log_path,
            }],
            directories: Vec::new(),
        });
        let index = Arc::new(LogSearchIndex::open_or_create(&index_dir).unwrap());
        let app = LogSearchApp::new(config, index);

        let response = app
            .search(SearchRequest {
                query: "needle".to_string(),
                regex: false,
                case_insensitive: false,
                whole_word: false,
                limit: 20,
                cursor: None,
                file_ids: Vec::new(),
                context_before: 1,
                context_after: 1,
            })
            .unwrap();

        assert_eq!(response.total, 1);
        assert_eq!(response.hits[0].file_id, "app");
        assert_eq!(response.hits[0].content, "needle line");
        assert_eq!(response.hits[0].before, vec!["alpha"]);
        assert_eq!(response.hits[0].after, vec!["omega"]);
    }
}
