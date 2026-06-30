use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppConfig {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub index: IndexConfig,
    #[serde(default)]
    pub files: Vec<LogFileConfig>,
    #[serde(default)]
    pub directories: Vec<LogDirectoryConfig>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    #[serde(default = "default_addr")]
    pub addr: String,
    #[serde(default)]
    pub auth: Option<AuthConfig>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AuthConfig {
    #[serde(default)]
    pub enabled: bool,
    pub username: String,
    pub password: String,
    #[serde(default = "default_auth_realm")]
    pub realm: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IndexConfig {
    #[serde(default = "default_index_dir")]
    pub dir: PathBuf,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LogFileConfig {
    pub id: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LogDirectoryConfig {
    pub id: String,
    pub path: PathBuf,
    #[serde(default = "default_directory_include")]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub recursive: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            addr: default_addr(),
            auth: None,
        }
    }
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            dir: default_index_dir(),
        }
    }
}

impl AppConfig {
    pub fn load(path: impl Into<PathBuf>) -> anyhow::Result<Self> {
        let path = path.into();
        let source = fs::read_to_string(&path)?;
        let mut cfg: Self = toml::from_str(&source)?;
        let config_path = absolutize(&path)?;
        let base = config_path.parent().unwrap_or_else(|| Path::new("."));

        if cfg.index.dir.is_relative() {
            cfg.index.dir = base.join(&cfg.index.dir);
        }
        cfg.index.dir = absolutize(&cfg.index.dir)?;

        for file in &mut cfg.files {
            if file.path.is_relative() {
                file.path = base.join(&file.path);
            }
            file.path = absolutize(&file.path)?;
        }

        for directory in &mut cfg.directories {
            validate_directory_path(&directory.path)?;
            if directory.path.is_relative() {
                directory.path = base.join(&directory.path);
            }
            directory.path = absolutize(&directory.path)?;
        }

        validate_auth_config(&cfg.server.auth)?;

        Ok(cfg)
    }

    pub fn desktop_default(index_dir: PathBuf) -> Self {
        Self {
            server: ServerConfig {
                addr: "127.0.0.1:0".to_string(),
                auth: None,
            },
            index: IndexConfig { dir: index_dir },
            files: Vec::new(),
            directories: Vec::new(),
        }
    }

    pub fn save(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn upsert_file(&mut self, path: PathBuf) -> anyhow::Result<String> {
        let path = absolutize(&path)?;
        if let Some(file) = self.files.iter().find(|file| same_path(&file.path, &path)) {
            return Ok(file.id.clone());
        }
        let id = unique_source_id("file", &path, self.all_source_ids());
        self.files.push(LogFileConfig {
            id: id.clone(),
            path,
        });
        Ok(id)
    }

    pub fn upsert_directory(&mut self, path: PathBuf, recursive: bool) -> anyhow::Result<String> {
        validate_directory_path(&path)?;
        let path = absolutize(&path)?;
        if let Some(directory) = self
            .directories
            .iter()
            .find(|directory| same_path(&directory.path, &path))
        {
            return Ok(directory.id.clone());
        }
        let id = unique_source_id("dir", &path, self.all_source_ids());
        self.directories.push(LogDirectoryConfig {
            id: id.clone(),
            path,
            include: default_directory_include(),
            exclude: Vec::new(),
            recursive,
        });
        Ok(id)
    }

    pub fn remove_file(&mut self, id: &str) -> bool {
        let before = self.files.len();
        self.files.retain(|file| file.id != id);
        self.files.len() != before
    }

    pub fn remove_directory(&mut self, id: &str) -> bool {
        let before = self.directories.len();
        self.directories.retain(|directory| directory.id != id);
        self.directories.len() != before
    }

    pub fn clear_sources(&mut self) {
        self.files.clear();
        self.directories.clear();
    }

    pub fn update_directory(
        &mut self,
        id: &str,
        recursive: bool,
        include: Vec<String>,
        exclude: Vec<String>,
    ) -> anyhow::Result<()> {
        let Some(directory) = self
            .directories
            .iter_mut()
            .find(|directory| directory.id == id)
        else {
            anyhow::bail!("directory source not found: {id}");
        };
        directory.recursive = recursive;
        directory.include = normalize_patterns(include, default_directory_include());
        directory.exclude = normalize_patterns(exclude, Vec::new());
        Ok(())
    }

    fn all_source_ids(&self) -> Vec<String> {
        self.files
            .iter()
            .map(|file| file.id.clone())
            .chain(
                self.directories
                    .iter()
                    .map(|directory| directory.id.clone()),
            )
            .collect()
    }
}

fn normalize_patterns(patterns: Vec<String>, fallback: Vec<String>) -> Vec<String> {
    let normalized = patterns
        .into_iter()
        .map(|pattern| pattern.trim().to_string())
        .filter(|pattern| !pattern.is_empty())
        .collect::<Vec<_>>();
    if normalized.is_empty() {
        fallback
    } else {
        normalized
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    left == right
}

fn unique_source_id(prefix: &str, path: &Path, existing: Vec<String>) -> String {
    let stem = path
        .file_stem()
        .or_else(|| path.file_name())
        .and_then(|value| value.to_str())
        .unwrap_or("logs");
    let slug = slugify(stem);
    let base = if slug.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}-{slug}")
    };
    let existing = existing.into_iter().collect::<std::collections::BTreeSet<_>>();
    if !existing.contains(&base) {
        return base;
    }
    for index in 2.. {
        let candidate = format!("{base}-{index}");
        if !existing.contains(&candidate) {
            return candidate;
        }
    }
    unreachable!("unbounded source id generation should always find a candidate")
}

fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    slug.trim_matches('-').to_string()
}

fn validate_auth_config(auth: &Option<AuthConfig>) -> anyhow::Result<()> {
    let Some(auth) = auth.as_ref().filter(|auth| auth.enabled) else {
        return Ok(());
    };

    if auth.username.is_empty() {
        anyhow::bail!("server.auth.username must not be empty when auth is enabled");
    }
    if auth.password.is_empty() {
        anyhow::bail!("server.auth.password must not be empty when auth is enabled");
    }

    Ok(())
}

fn validate_directory_path(path: &Path) -> anyhow::Result<()> {
    let source = path.to_string_lossy();
    if source.contains('*') || source.contains('?') || source.contains('[') {
        anyhow::bail!(
            "directories.path must be a real directory, put patterns in include instead: path = {:?}",
            path
        );
    }
    Ok(())
}

fn absolutize(path: &Path) -> anyhow::Result<PathBuf> {
    if path.exists() {
        return Ok(path.canonicalize()?);
    }

    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }

    Ok(std::env::current_dir()?.join(path))
}

fn default_addr() -> String {
    "0.0.0.0:12457".to_string()
}

fn default_index_dir() -> PathBuf {
    PathBuf::from("./data/index")
}

fn default_auth_realm() -> String {
    "Log Search".to_string()
}

fn default_directory_include() -> Vec<String> {
    vec![
        "*.log".to_string(),
        "*.gz".to_string(),
        "*.zst".to_string(),
        "*.bz2".to_string(),
        "*.xz".to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_directory_sources_with_default_log_patterns() {
        let dir = tempfile::tempdir().unwrap();
        let logs_dir = dir.path().join("logs");
        std::fs::create_dir(&logs_dir).unwrap();
        let config_path = dir.path().join("config.toml");
        std::fs::write(
            &config_path,
            r#"
[index]
dir = "./index"

[[directories]]
id = "release"
path = "./logs"
"#,
        )
        .unwrap();

        let config = AppConfig::load(&config_path).unwrap();

        assert_eq!(config.directories.len(), 1);
        assert_eq!(config.directories[0].id, "release");
        assert_eq!(config.directories[0].path, logs_dir.canonicalize().unwrap());
        assert_eq!(
            config.directories[0].include,
            vec!["*.log", "*.gz", "*.zst", "*.bz2", "*.xz"]
        );
        assert!(config.directories[0].exclude.is_empty());
        assert!(!config.directories[0].recursive);
    }

    #[test]
    fn saves_and_loads_desktop_file_source() {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("app.log");
        std::fs::write(&log_path, "hello\n").unwrap();
        let config_path = dir.path().join("config.toml");
        let mut config = AppConfig::desktop_default(dir.path().join("indexes/default"));

        let id = config.upsert_file(log_path.clone()).unwrap();
        config.save(&config_path).unwrap();
        let loaded = AppConfig::load(&config_path).unwrap();

        assert_eq!(id, "file-app");
        assert_eq!(loaded.files.len(), 1);
        assert_eq!(loaded.files[0].id, "file-app");
        assert_eq!(loaded.files[0].path, log_path.canonicalize().unwrap());
        assert_eq!(
            loaded.index.dir,
            dir.path().join("indexes/default").canonicalize().unwrap_or_else(|_| dir.path().join("indexes/default"))
        );
    }

    #[test]
    fn upsert_directory_uses_default_patterns_and_deduplicates_path() {
        let dir = tempfile::tempdir().unwrap();
        let logs_dir = dir.path().join("my logs");
        std::fs::create_dir(&logs_dir).unwrap();
        let mut config = AppConfig::desktop_default(dir.path().join("index"));

        let first = config.upsert_directory(logs_dir.clone(), true).unwrap();
        let second = config.upsert_directory(logs_dir.clone(), false).unwrap();

        assert_eq!(first, "dir-my-logs");
        assert_eq!(second, "dir-my-logs");
        assert_eq!(config.directories.len(), 1);
        assert!(config.directories[0].recursive);
        assert_eq!(
            config.directories[0].include,
            vec!["*.log", "*.gz", "*.zst", "*.bz2", "*.xz"]
        );
    }

    #[test]
    fn removes_file_and_directory_sources_by_id() {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("app.log");
        let logs_dir = dir.path().join("logs");
        std::fs::write(&log_path, "hello\n").unwrap();
        std::fs::create_dir(&logs_dir).unwrap();
        let mut config = AppConfig::desktop_default(dir.path().join("index"));
        config.upsert_file(log_path).unwrap();
        config.upsert_directory(logs_dir, true).unwrap();

        assert!(config.remove_file("file-app"));
        assert!(config.remove_directory("dir-logs"));
        assert!(!config.remove_file("missing"));
        assert!(!config.remove_directory("missing"));
        assert!(config.files.is_empty());
        assert!(config.directories.is_empty());
    }

    #[test]
    fn clears_all_desktop_sources() {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("app.log");
        let logs_dir = dir.path().join("logs");
        std::fs::write(&log_path, "hello\n").unwrap();
        std::fs::create_dir(&logs_dir).unwrap();
        let mut config = AppConfig::desktop_default(dir.path().join("index"));
        config.upsert_file(log_path).unwrap();
        config.upsert_directory(logs_dir, true).unwrap();

        config.clear_sources();

        assert!(config.files.is_empty());
        assert!(config.directories.is_empty());
    }

    #[test]
    fn updates_directory_options_and_normalizes_empty_patterns() {
        let dir = tempfile::tempdir().unwrap();
        let logs_dir = dir.path().join("logs");
        std::fs::create_dir(&logs_dir).unwrap();
        let mut config = AppConfig::desktop_default(dir.path().join("index"));
        config.upsert_directory(logs_dir, true).unwrap();

        config
            .update_directory(
                "dir-logs",
                false,
                vec![" *.log ".to_string(), "".to_string(), "*.txt".to_string()],
                vec![" debug.log ".to_string(), "".to_string()],
            )
            .unwrap();

        assert!(!config.directories[0].recursive);
        assert_eq!(config.directories[0].include, vec!["*.log", "*.txt"]);
        assert_eq!(config.directories[0].exclude, vec!["debug.log"]);

        config
            .update_directory("dir-logs", true, Vec::new(), Vec::new())
            .unwrap();

        assert!(config.directories[0].recursive);
        assert_eq!(
            config.directories[0].include,
            vec!["*.log", "*.gz", "*.zst", "*.bz2", "*.xz"]
        );
        assert!(config.directories[0].exclude.is_empty());
    }

    #[test]
    fn rejects_glob_patterns_in_directory_path() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.toml");
        std::fs::write(
            &config_path,
            r#"
[[directories]]
id = "release"
path = "./logs/**"
include = ["*.log"]
"#,
        )
        .unwrap();

        let err = AppConfig::load(&config_path).unwrap_err();

        assert!(
            err.to_string()
                .contains("directories.path must be a real directory")
        );
        assert!(err.to_string().contains("put patterns in include instead"));
    }

    #[test]
    fn server_auth_defaults_to_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.toml");
        std::fs::write(&config_path, "").unwrap();

        let config = AppConfig::load(&config_path).unwrap();

        assert!(config.server.auth.is_none());
    }

    #[test]
    fn loads_server_basic_auth_config() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.toml");
        std::fs::write(
            &config_path,
            r#"
[server]
addr = "127.0.0.1:12457"

[server.auth]
enabled = true
username = "admin"
password = "secret"
realm = "Private Logs"
"#,
        )
        .unwrap();

        let config = AppConfig::load(&config_path).unwrap();
        let auth = config.server.auth.unwrap();

        assert!(auth.enabled);
        assert_eq!(auth.username, "admin");
        assert_eq!(auth.password, "secret");
        assert_eq!(auth.realm, "Private Logs");
    }

    #[test]
    fn rejects_enabled_auth_without_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.toml");
        std::fs::write(
            &config_path,
            r#"
[server.auth]
enabled = true
username = ""
password = "secret"
"#,
        )
        .unwrap();

        let err = AppConfig::load(&config_path).unwrap_err();

        assert!(
            err.to_string()
                .contains("server.auth.username must not be empty")
        );
    }
}
