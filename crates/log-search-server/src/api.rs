use axum::{
    Json, Router,
    extract::{Query, State},
    http::{Request, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use log_search_core::{
    app::{LogSearchApp, StatusSnapshot},
    config::{AppConfig, AuthConfig},
    index::{IndexStatus, LogSearchIndex},
    search::{AroundRequest, AroundResponse, SearchRequest, SearchResponse},
    tail::{TailError, TailLine, initial_tail_snapshot, read_new_tail_lines, resolve_tail_path},
    watcher::DiscoveredFileSource,
};
use serde::{Deserialize, Serialize};
use std::{
    convert::Infallible,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

#[derive(Clone)]
pub struct AppState {
    config_path: PathBuf,
    app: Arc<RwLock<LogSearchApp>>,
}

impl AppState {
    pub fn new(config: Arc<AppConfig>, index: Arc<LogSearchIndex>) -> Self {
        Self::with_config_path(config, index, PathBuf::from("config.toml"))
    }

    pub fn with_config_path(
        config: Arc<AppConfig>,
        index: Arc<LogSearchIndex>,
        config_path: PathBuf,
    ) -> Self {
        Self {
            config_path,
            app: Arc::new(RwLock::new(LogSearchApp::new(config, index))),
        }
    }

    pub fn app(&self) -> Result<LogSearchApp, ApiError> {
        self.app
            .read()
            .map(|app| app.clone())
            .map_err(|_| ApiError::internal("app state lock poisoned"))
    }

    pub fn config(&self) -> Result<Arc<AppConfig>, ApiError> {
        Ok(self.app()?.config)
    }

    fn replace_config(&self, config: AppConfig) -> Result<(), ApiError> {
        let current = self.app()?;
        let next = LogSearchApp::new(Arc::new(config), current.index);
        next.start_background_indexing();
        *self
            .app
            .write()
            .map_err(|_| ApiError::internal("app state lock poisoned"))? = next;
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusResponse {
    files: usize,
    directories: usize,
    file_sources: Vec<FileSourceResponse>,
    configured_directories: Vec<DirectorySourceResponse>,
    discovered_files: Vec<DiscoveredFileResponse>,
    discovered_files_truncated: bool,
    index_dir: String,
    watched_directories: Vec<String>,
    indexing: Vec<IndexStatus>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileSourceResponse {
    id: String,
    path: String,
    kind: String,
    source: String,
    directory_id: Option<String>,
    exists: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DirectorySourceResponse {
    id: String,
    path: String,
    recursive: bool,
    include: Vec<String>,
    exclude: Vec<String>,
    exists: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DiscoveredFileResponse {
    id: String,
    path: String,
    kind: String,
    source: String,
    directory_id: Option<String>,
    exists: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorResponse {
    error: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TailQuery {
    file_id: String,
    #[serde(default = "default_tail_lines")]
    lines: usize,
    #[serde(default)]
    offset: Option<u64>,
    #[serde(default)]
    next_line_no: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddPathsRequest {
    paths: Vec<String>,
    #[serde(default)]
    recursive: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveSourceRequest {
    id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateDirectoryRequest {
    id: String,
    recursive: bool,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsListQuery {
    path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TailEvent {
    path: String,
    offset: u64,
    next_line_no: u64,
    lines: Vec<TailLine>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FsListEntry {
    name: String,
    path: String,
    is_dir: bool,
    is_file: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FsListResponse {
    path: String,
    parent: Option<String>,
    entries: Vec<FsListEntry>,
}

pub fn router(state: AppState, static_dir: PathBuf) -> Router {
    let index_html = static_dir.join("index.html");
    let auth = state.config().ok().and_then(|config| {
        config
            .server
            .auth
            .as_ref()
            .filter(|auth| auth.enabled)
            .cloned()
    });

    let app = Router::new()
        .route("/api/status", get(status))
        .route("/api/search", post(search))
        .route("/api/around", post(around))
        .route("/api/tail", get(tail))
        .route("/api/fs/list", get(list_fs))
        .route("/api/sources/paths", post(add_paths))
        .route("/api/sources/files/remove", post(remove_file))
        .route("/api/sources/directories/remove", post(remove_directory))
        .route("/api/sources/directories/update", post(update_directory))
        .fallback_service(ServeDir::new(&static_dir).fallback(ServeFile::new(index_html)))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    match auth {
        Some(auth) => app
            .layer(middleware::from_fn_with_state(auth, require_basic_auth))
            .with_state(state),
        None => app.with_state(state),
    }
}

async fn require_basic_auth(
    State(auth): State<AuthConfig>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let authorized = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_basic_credentials)
        .is_some_and(|(username, password)| username == auth.username && password == auth.password);

    if authorized {
        return next.run(req).await;
    }

    unauthorized_response(&auth.realm)
}

fn parse_basic_credentials(value: &str) -> Option<(String, String)> {
    let encoded = value.strip_prefix("Basic ")?;
    let decoded = decode_base64(encoded.trim())?;
    let credentials = String::from_utf8(decoded).ok()?;
    let (username, password) = credentials.split_once(':')?;
    Some((username.to_string(), password.to_string()))
}

fn unauthorized_response(realm: &str) -> Response {
    let challenge = format!("Basic realm=\"{}\"", realm.replace('"', ""));
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, challenge)],
    )
        .into_response()
}

fn decode_base64(value: &str) -> Option<Vec<u8>> {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }

    let mut output = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks_exact(4) {
        let mut values = [0_u8; 4];
        let mut padding = 0;
        for (idx, byte) in chunk.iter().enumerate() {
            values[idx] = match *byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' if idx >= 2 => {
                    padding += 1;
                    0
                }
                _ => return None,
            };
        }
        if padding > 0 && !chunk[4 - padding..].iter().all(|byte| *byte == b'=') {
            return None;
        }

        output.push((values[0] << 2) | (values[1] >> 4));
        if padding < 2 {
            output.push((values[1] << 4) | (values[2] >> 2));
        }
        if padding == 0 {
            output.push((values[2] << 6) | values[3]);
        }
    }

    Some(output)
}

async fn around(
    State(state): State<AppState>,
    Json(req): Json<AroundRequest>,
) -> Result<Json<AroundResponse>, ApiError> {
    state.app()?.around(req).map(Json).map_err(ApiError::from)
}

async fn status(State(state): State<AppState>) -> Result<Json<StatusResponse>, ApiError> {
    Ok(Json(status_response(state.app()?.status())))
}

async fn tail(
    State(state): State<AppState>,
    Query(query): Query<TailQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let app = state.app()?;
    let path = resolve_tail_path(&app.config, &query.file_id).map_err(ApiError::from_tail)?;
    let (tx, rx) = mpsc::channel::<Result<Event, Infallible>>(32);
    let lines = query.lines;
    let offset = query.offset;
    let next_line_no = query.next_line_no;

    tokio::task::spawn_blocking(move || {
        let mut sent_initial = false;
        let mut snapshot = match (offset, next_line_no) {
            (Some(offset), Some(next_line_no)) => read_new_tail_lines(&path, offset, next_line_no),
            _ => initial_tail_snapshot(&path, lines),
        };

        loop {
            match snapshot {
                Ok(payload) => {
                    let event = TailEvent {
                        path: payload.path.to_string_lossy().to_string(),
                        offset: payload.offset,
                        next_line_no: payload.next_line_no,
                        lines: payload.lines,
                    };
                    let should_send = !sent_initial || !event.lines.is_empty();
                    sent_initial = true;
                    if should_send {
                        let Ok(data) = serde_json::to_string(&event) else {
                            break;
                        };
                        if tx
                            .blocking_send(Ok(Event::default().event("tail").data(data)))
                            .is_err()
                        {
                            break;
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    snapshot = read_new_tail_lines(&path, event.offset, event.next_line_no);
                }
                Err(err) => {
                    let data = serde_json::json!({ "error": err.to_string() }).to_string();
                    let _ = tx.blocking_send(Ok(Event::default().event("error").data(data)));
                    break;
                }
            }
        }
    });

    Ok(Sse::new(ReceiverStream::new(rx)).keep_alive(KeepAlive::default()))
}

async fn list_fs(Query(query): Query<FsListQuery>) -> Result<Json<FsListResponse>, ApiError> {
    let path = query
        .path
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    let path = path
        .canonicalize()
        .map_err(|error| ApiError::bad_request(format!("failed to open path: {error}")))?;
    if !path.is_dir() {
        return Err(ApiError::bad_request("path is not a directory"));
    }

    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&path).map_err(ApiError::from)? {
        let entry = entry.map_err(ApiError::from)?;
        let entry_path = entry.path();
        let file_type = entry.file_type().map_err(ApiError::from)?;
        entries.push(FsListEntry {
            name: entry.file_name().to_string_lossy().to_string(),
            path: entry_path.to_string_lossy().to_string(),
            is_dir: file_type.is_dir(),
            is_file: file_type.is_file(),
        });
    }
    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });

    Ok(Json(FsListResponse {
        parent: path
            .parent()
            .map(|parent| parent.to_string_lossy().to_string()),
        path: path.to_string_lossy().to_string(),
        entries,
    }))
}

fn file_source_response(file: &log_search_core::watcher::DiscoveredFile) -> FileSourceResponse {
    let directory_id = match &file.source {
        DiscoveredFileSource::Directory { directory_id } => Some(directory_id.clone()),
        DiscoveredFileSource::ConfiguredFile => None,
    };
    FileSourceResponse {
        id: file.id.clone(),
        path: file.path.to_string_lossy().to_string(),
        kind: file.kind.as_str().to_string(),
        source: file.source.as_str().to_string(),
        directory_id,
        exists: file.exists,
    }
}

fn discovered_file_response(
    file: &log_search_core::watcher::DiscoveredFile,
) -> DiscoveredFileResponse {
    let source = file_source_response(file);
    DiscoveredFileResponse {
        id: source.id,
        path: source.path,
        kind: source.kind,
        source: source.source,
        directory_id: source.directory_id,
        exists: source.exists,
    }
}

async fn search(
    State(state): State<AppState>,
    Json(req): Json<SearchRequest>,
) -> Result<Json<SearchResponse>, ApiError> {
    state.app()?.search(req).map(Json).map_err(ApiError::from)
}

async fn add_paths(
    State(state): State<AppState>,
    Json(req): Json<AddPathsRequest>,
) -> Result<Json<StatusResponse>, ApiError> {
    if req.paths.is_empty() {
        return status(State(state)).await;
    }
    update_config(&state, |config| {
        for path in req.paths {
            add_path_source(config, Path::new(&path), req.recursive)?;
        }
        Ok(())
    })?;
    status(State(state)).await
}

async fn remove_file(
    State(state): State<AppState>,
    Json(req): Json<RemoveSourceRequest>,
) -> Result<Json<StatusResponse>, ApiError> {
    update_config(&state, |config| {
        if !config.remove_file(&req.id) {
            anyhow::bail!("file source not found: {}", req.id);
        }
        Ok(())
    })?;
    status(State(state)).await
}

async fn remove_directory(
    State(state): State<AppState>,
    Json(req): Json<RemoveSourceRequest>,
) -> Result<Json<StatusResponse>, ApiError> {
    update_config(&state, |config| {
        if !config.remove_directory(&req.id) {
            anyhow::bail!("directory source not found: {}", req.id);
        }
        Ok(())
    })?;
    status(State(state)).await
}

async fn update_directory(
    State(state): State<AppState>,
    Json(req): Json<UpdateDirectoryRequest>,
) -> Result<Json<StatusResponse>, ApiError> {
    update_config(&state, |config| {
        config.update_directory(&req.id, req.recursive, req.include, req.exclude)
    })?;
    status(State(state)).await
}

fn update_config(
    state: &AppState,
    update: impl FnOnce(&mut AppConfig) -> anyhow::Result<()>,
) -> Result<(), ApiError> {
    let mut config = (*state.config()?).clone();
    update(&mut config).map_err(ApiError::from)?;
    config.save(&state.config_path).map_err(ApiError::from)?;
    state.replace_config(config)
}

fn add_path_source(config: &mut AppConfig, path: &Path, recursive: bool) -> anyhow::Result<()> {
    if path.is_dir() {
        config.upsert_directory(path.to_path_buf(), recursive)?;
    } else {
        config.upsert_file(path.to_path_buf())?;
    }
    Ok(())
}

fn status_response(snapshot: StatusSnapshot) -> StatusResponse {
    StatusResponse {
        files: snapshot.files,
        directories: snapshot.directories,
        file_sources: snapshot
            .file_sources
            .iter()
            .map(file_source_response)
            .collect(),
        configured_directories: snapshot
            .configured_directories
            .iter()
            .map(|directory| DirectorySourceResponse {
                id: directory.id.clone(),
                path: directory.path.to_string_lossy().to_string(),
                recursive: directory.recursive,
                include: directory.include.clone(),
                exclude: directory.exclude.clone(),
                exists: directory.exists,
            })
            .collect(),
        discovered_files: snapshot
            .discovered_files
            .iter()
            .map(discovered_file_response)
            .collect(),
        discovered_files_truncated: snapshot.discovered_files_truncated,
        index_dir: snapshot.index_dir.to_string_lossy().to_string(),
        watched_directories: snapshot
            .watched_directories
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        indexing: snapshot.indexing,
    }
}

pub struct ApiError {
    status: StatusCode,
    error: anyhow::Error,
}

impl ApiError {
    fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            error: anyhow::anyhow!(message.into()),
        }
    }

    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            error: anyhow::anyhow!(message.into()),
        }
    }

    fn from_tail(error: TailError) -> Self {
        let status = match error {
            TailError::EmptyFileId => StatusCode::BAD_REQUEST,
            TailError::NotFound(_) => StatusCode::NOT_FOUND,
            TailError::NotHot | TailError::Missing(_) => StatusCode::CONFLICT,
        };
        Self {
            status,
            error: error.into(),
        }
    }
}

impl<E> From<E> for ApiError
where
    E: Into<anyhow::Error>,
{
    fn from(value: E) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            error: value.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorResponse {
                error: self.error.to_string(),
            }),
        )
            .into_response()
    }
}

pub(crate) fn default_tail_lines() -> usize {
    10
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, header},
    };
    use log_search_core::{
        config::{IndexConfig, LogFileConfig, ServerConfig},
        index::LogSearchIndex,
    };
    use tower::ServiceExt;

    #[test]
    fn tail_defaults_to_linux_tail_line_count() {
        assert_eq!(default_tail_lines(), 10);
    }

    #[tokio::test]
    async fn router_rejects_requests_without_basic_auth_when_enabled() {
        let (app, _dir) = test_router_with_auth("admin", "secret");

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            "Basic realm=\"Log Search\""
        );
    }

    #[tokio::test]
    async fn router_accepts_requests_with_valid_basic_auth_when_enabled() {
        let (app, _dir) = test_router_with_auth("admin", "secret");

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .header(header::AUTHORIZATION, "Basic YWRtaW46c2VjcmV0")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn router_rejects_requests_with_invalid_basic_auth_when_enabled() {
        let (app, _dir) = test_router_with_auth("admin", "secret");

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/status")
                    .header(header::AUTHORIZATION, "Basic YWRtaW46d3Jvbmc=")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            "Basic realm=\"Log Search\""
        );
    }

    #[tokio::test]
    async fn router_adds_remote_paths_to_config_and_status() {
        let dir = tempfile::tempdir().unwrap();
        let static_dir = dir.path().join("static");
        let config_path = dir.path().join("config.toml");
        let index_dir = dir.path().join("index");
        let log_path = dir.path().join("remote.log");
        std::fs::create_dir(&static_dir).unwrap();
        std::fs::write(static_dir.join("index.html"), "<!doctype html>").unwrap();
        std::fs::write(&log_path, "hello\n").unwrap();
        let config = AppConfig {
            server: ServerConfig {
                addr: "127.0.0.1:0".to_string(),
                auth: None,
            },
            index: IndexConfig {
                dir: index_dir.clone(),
            },
            files: Vec::new(),
            directories: Vec::new(),
        };
        config.save(&config_path).unwrap();
        let index = Arc::new(LogSearchIndex::open_or_create(&index_dir).unwrap());
        let state = AppState::with_config_path(Arc::new(config), index, config_path.clone());
        let app = router(state, static_dir);

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/sources/paths")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(format!(
                        r#"{{"paths":["{}"],"recursive":false}}"#,
                        log_path.display()
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["files"], 1);
        let saved = AppConfig::load(config_path).unwrap();
        assert_eq!(saved.files.len(), 1);
        assert_eq!(
            json["fileSources"][0]["path"],
            saved.files[0].path.to_string_lossy().as_ref()
        );
    }

    #[tokio::test]
    async fn router_lists_remote_filesystem_entries() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("logs");
        let child_dir = root.join("archive");
        let child_file = root.join("app.log");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&child_dir).unwrap();
        std::fs::write(&child_file, "hello\n").unwrap();
        let static_dir = dir.path().join("static");
        let config_path = dir.path().join("config.toml");
        let index_dir = dir.path().join("index");
        std::fs::create_dir(&static_dir).unwrap();
        std::fs::write(static_dir.join("index.html"), "<!doctype html>").unwrap();
        let config = Arc::new(AppConfig {
            server: ServerConfig {
                addr: "127.0.0.1:0".to_string(),
                auth: None,
            },
            index: IndexConfig {
                dir: index_dir.clone(),
            },
            files: Vec::new(),
            directories: Vec::new(),
        });
        let index = Arc::new(LogSearchIndex::open_or_create(&index_dir).unwrap());
        let app = router(
            AppState::with_config_path(config, index, config_path),
            static_dir,
        );

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/fs/list?path={}", root.to_string_lossy()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let canonical_root = root.canonicalize().unwrap();
        assert_eq!(json["path"], canonical_root.to_string_lossy().as_ref());
        assert_eq!(json["entries"][0]["name"], "archive");
        assert_eq!(json["entries"][0]["isDir"], true);
        assert_eq!(json["entries"][1]["name"], "app.log");
        assert_eq!(json["entries"][1]["isFile"], true);
    }

    fn test_router_with_auth(username: &str, password: &str) -> (Router, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let index_dir = dir.path().join("index");
        let static_dir = dir.path().join("static");
        std::fs::create_dir(&static_dir).unwrap();
        std::fs::write(static_dir.join("index.html"), "<!doctype html>").unwrap();
        let config = Arc::new(AppConfig {
            server: ServerConfig {
                addr: "127.0.0.1:0".to_string(),
                auth: Some(log_search_core::config::AuthConfig {
                    enabled: true,
                    username: username.to_string(),
                    password: password.to_string(),
                    realm: "Log Search".to_string(),
                }),
            },
            index: IndexConfig { dir: index_dir },
            files: vec![LogFileConfig {
                id: "app".to_string(),
                path: dir.path().join("app.log"),
            }],
            directories: Vec::new(),
        });
        std::fs::write(&config.files[0].path, "").unwrap();
        let index = Arc::new(LogSearchIndex::open_or_create(&config.index.dir).unwrap());
        (router(AppState::new(config, index), static_dir), dir)
    }
}
