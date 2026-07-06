use crate::state::{DesktopState, desktop_config_path};
use log_search_core::config::AppConfig;
use log_search_core::{
    app::{DirectoryStatus, StatusSnapshot},
    index::rebuild_index_storage,
    search::{AroundRequest, AroundResponse, SearchRequest, SearchResponse},
    tail::TailSnapshot,
    watcher::{DiscoveredFile, DiscoveredFileSource},
};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopStatusResponse {
    files: usize,
    directories: usize,
    file_sources: Vec<DesktopFileSource>,
    configured_directories: Vec<DesktopDirectorySource>,
    discovered_files: Vec<DesktopFileSource>,
    discovered_files_truncated: bool,
    index_dir: String,
    watched_directories: Vec<String>,
    config_path: String,
    configured: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopFileSource {
    id: String,
    path: String,
    kind: String,
    source: String,
    directory_id: Option<String>,
    exists: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopDirectorySource {
    id: String,
    path: String,
    recursive: bool,
    include: Vec<String>,
    exclude: Vec<String>,
    exists: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopConnectionConfigResponse {
    path: String,
    source: String,
}

#[tauri::command]
pub fn desktop_load_connections(app: AppHandle) -> Result<DesktopConnectionConfigResponse, String> {
    let path = desktop_connections_path(&app_data_dir(&app)?);
    let source = if path.exists() {
        fs::read_to_string(&path).map_err(error_string)?
    } else {
        String::new()
    };
    Ok(DesktopConnectionConfigResponse {
        path: path.to_string_lossy().to_string(),
        source,
    })
}

#[tauri::command]
pub fn desktop_save_connections(app: AppHandle, source: String) -> Result<String, String> {
    let data_dir = app_data_dir(&app)?;
    fs::create_dir_all(&data_dir).map_err(error_string)?;
    let path = desktop_connections_path(&data_dir);
    fs::write(&path, source).map_err(error_string)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn desktop_status(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<DesktopStatusResponse, String> {
    let data_dir = app_data_dir(&app)?;
    let config_path = desktop_config_path(&data_dir);
    let app = state.app(data_dir).map_err(error_string)?;
    Ok(status_response(app.status(), config_path))
}

#[tauri::command]
pub fn desktop_search(
    app: AppHandle,
    state: State<'_, DesktopState>,
    req: SearchRequest,
) -> Result<SearchResponse, String> {
    let app = state.app(app_data_dir(&app)?).map_err(error_string)?;
    app.search(req).map_err(error_string)
}

#[tauri::command]
pub fn desktop_around(
    app: AppHandle,
    state: State<'_, DesktopState>,
    req: AroundRequest,
) -> Result<AroundResponse, String> {
    let app = state.app(app_data_dir(&app)?).map_err(error_string)?;
    app.around(req).map_err(error_string)
}

#[tauri::command]
pub fn desktop_tail_snapshot(
    app: AppHandle,
    state: State<'_, DesktopState>,
    file_id: String,
    lines: usize,
) -> Result<TailSnapshot, String> {
    let app = state.app(app_data_dir(&app)?).map_err(error_string)?;
    app.tail_snapshot(&file_id, lines).map_err(error_string)
}

#[tauri::command]
pub fn desktop_clear_index(app: AppHandle, state: State<'_, DesktopState>) -> Result<(), String> {
    let data_dir = app_data_dir(&app)?;
    let app_state = state.app(data_dir).map_err(error_string)?;
    rebuild_index_storage(&app_state.config.index.dir).map_err(error_string)?;
    state.reset();
    Ok(())
}

#[tauri::command]
pub fn desktop_rebuild_index(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    desktop_clear_index(app, state)
}

#[tauri::command]
pub async fn desktop_pick_files(_app: AppHandle) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub async fn desktop_pick_directory(_app: AppHandle) -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
pub async fn desktop_add_files(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<DesktopStatusResponse, String> {
    let Some(paths) = app.dialog().file().blocking_pick_files() else {
        return desktop_status(app, state);
    };
    let paths = paths
        .into_iter()
        .filter_map(|path| path.into_path().ok())
        .collect::<Vec<_>>();
    update_config(app, state, |config| {
        for path in paths {
            config.upsert_file(path)?;
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn desktop_add_directory(
    app: AppHandle,
    state: State<'_, DesktopState>,
    recursive: bool,
) -> Result<DesktopStatusResponse, String> {
    let Some(path) = app.dialog().file().blocking_pick_folder() else {
        return desktop_status(app, state);
    };
    let path = path.into_path().map_err(error_string)?;
    update_config(app, state, |config| {
        config.upsert_directory(path, recursive)?;
        Ok(())
    })
}

#[tauri::command]
pub fn desktop_add_paths(
    app: AppHandle,
    state: State<'_, DesktopState>,
    paths: Vec<String>,
    recursive: bool,
) -> Result<DesktopStatusResponse, String> {
    update_config(app, state, |config| {
        for path in paths {
            add_path_source(config, Path::new(&path), recursive)?;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn desktop_clear_workspace(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<DesktopStatusResponse, String> {
    let data_dir = app_data_dir(&app)?;
    let config_path = desktop_config_path(&data_dir);
    let mut config = if config_path.exists() {
        AppConfig::load(&config_path).map_err(error_string)?
    } else {
        AppConfig::desktop_default(data_dir.join("indexes/default"))
    };
    let index_dir = config.index.dir.clone();
    config.clear_sources();
    config.save(&config_path).map_err(error_string)?;
    state.reset();
    rebuild_index_storage(&index_dir).map_err(error_string)?;
    state.reset();
    desktop_status(app, state)
}

#[tauri::command]
pub fn desktop_remove_file(
    app: AppHandle,
    state: State<'_, DesktopState>,
    id: String,
) -> Result<DesktopStatusResponse, String> {
    update_config(app, state, |config| {
        if !config.remove_file(&id) {
            anyhow::bail!("file source not found: {id}");
        }
        Ok(())
    })
}

#[tauri::command]
pub fn desktop_remove_directory(
    app: AppHandle,
    state: State<'_, DesktopState>,
    id: String,
) -> Result<DesktopStatusResponse, String> {
    update_config(app, state, |config| {
        if !config.remove_directory(&id) {
            anyhow::bail!("directory source not found: {id}");
        }
        Ok(())
    })
}

#[tauri::command]
pub fn desktop_update_directory(
    app: AppHandle,
    state: State<'_, DesktopState>,
    id: String,
    recursive: bool,
    include: Vec<String>,
    exclude: Vec<String>,
) -> Result<DesktopStatusResponse, String> {
    update_config(app, state, |config| {
        config.update_directory(&id, recursive, include, exclude)?;
        Ok(())
    })
}

fn app_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(error_string)
}

fn desktop_connections_path(data_dir: &Path) -> PathBuf {
    data_dir.join("client-connections.json")
}

fn update_config(
    app: AppHandle,
    state: State<'_, DesktopState>,
    update: impl FnOnce(&mut AppConfig) -> anyhow::Result<()>,
) -> Result<DesktopStatusResponse, String> {
    let data_dir = app_data_dir(&app)?;
    let config_path = desktop_config_path(&data_dir);
    let mut config = if config_path.exists() {
        AppConfig::load(&config_path).map_err(error_string)?
    } else {
        AppConfig::desktop_default(data_dir.join("indexes/default"))
    };
    update(&mut config).map_err(error_string)?;
    config.save(&config_path).map_err(error_string)?;
    state.reset();
    desktop_status(app, state)
}

fn add_path_source(config: &mut AppConfig, path: &Path, recursive: bool) -> anyhow::Result<()> {
    if path.is_dir() {
        config.upsert_directory(path.to_path_buf(), recursive)?;
    } else {
        config.upsert_file(path.to_path_buf())?;
    }
    Ok(())
}

fn status_response(snapshot: StatusSnapshot, config_path: PathBuf) -> DesktopStatusResponse {
    let configured = !snapshot.file_sources.is_empty() || !snapshot.configured_directories.is_empty();
    DesktopStatusResponse {
        files: snapshot.files,
        directories: snapshot.directories,
        file_sources: snapshot.file_sources.iter().map(file_source).collect(),
        configured_directories: snapshot
            .configured_directories
            .iter()
            .map(directory_source)
            .collect(),
        discovered_files: snapshot.discovered_files.iter().map(file_source).collect(),
        discovered_files_truncated: snapshot.discovered_files_truncated,
        index_dir: snapshot.index_dir.to_string_lossy().to_string(),
        watched_directories: snapshot
            .watched_directories
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        config_path: config_path.to_string_lossy().to_string(),
        configured,
    }
}

fn file_source(file: &DiscoveredFile) -> DesktopFileSource {
    let directory_id = match &file.source {
        DiscoveredFileSource::Directory { directory_id } => Some(directory_id.clone()),
        DiscoveredFileSource::ConfiguredFile => None,
    };
    DesktopFileSource {
        id: file.id.clone(),
        path: file.path.to_string_lossy().to_string(),
        kind: file.kind.as_str().to_string(),
        source: file.source.as_str().to_string(),
        directory_id,
        exists: file.exists,
    }
}

fn directory_source(directory: &DirectoryStatus) -> DesktopDirectorySource {
    DesktopDirectorySource {
        id: directory.id.clone(),
        path: directory.path.to_string_lossy().to_string(),
        recursive: directory.recursive,
        include: directory.include.clone(),
        exclude: directory.exclude.clone(),
        exists: directory.exists,
    }
}

fn error_string(error: impl std::fmt::Display) -> String {
    error.to_string()
}
