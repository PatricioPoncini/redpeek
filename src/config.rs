//! User configuration: connection profiles and UI defaults.
//!
//! Lives at `$XDG_CONFIG_HOME/redpeek/config.toml` (or `~/.config/redpeek/config.toml`).
//! A missing file is not an error: defaults are used.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_URL: &str = "redis://127.0.0.1:6379";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not read config file {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("invalid config file {path}: {source}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("unknown profile '{name}' (available: {available})")]
    UnknownProfile { name: String, available: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Profile used when neither `--url` nor `--profile` is given.
    pub default_profile: Option<String>,
    /// Separator used to group keys into folders.
    pub separator: String,
    /// `COUNT` hint for each `SCAN` round-trip.
    pub scan_count: usize,
    /// Show the redis-cli command behind each action (toggle with `c`).
    pub show_commands: bool,
    pub profiles: BTreeMap<String, Profile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_profile: None,
            separator: ":".into(),
            scan_count: 500,
            show_commands: true,
            profiles: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub url: String,
    #[serde(default)]
    pub db: Option<i64>,
    /// Block writes for this profile (recommended for production).
    #[serde(default)]
    pub readonly: bool,
}

/// A resolved connection target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub url: String,
    pub db: Option<i64>,
    pub readonly: bool,
}

impl Config {
    /// Loads the config from `path`. A missing file yields the defaults.
    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map_err(|source| ConfigError::Parse {
                path: path.to_path_buf(),
                source,
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(ConfigError::Read {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// Picks the connection target: explicit URL > explicit profile > default profile > localhost.
    pub fn resolve(&self, url: Option<&str>, profile: Option<&str>) -> Result<Target, ConfigError> {
        if let Some(url) = url {
            return Ok(Target {
                name: "custom".into(),
                url: url.into(),
                db: None,
                readonly: false,
            });
        }
        let name = profile
            .map(str::to_string)
            .or_else(|| self.default_profile.clone());
        match name {
            Some(name) => self
                .profile_target(&name)
                .ok_or_else(|| ConfigError::UnknownProfile {
                    available: self.profile_names().join(", "),
                    name,
                }),
            None => Ok(Target {
                name: "local".into(),
                url: DEFAULT_URL.into(),
                db: None,
                readonly: false,
            }),
        }
    }

    pub fn profile_target(&self, name: &str) -> Option<Target> {
        self.profiles.get(name).map(|p| Target {
            name: name.into(),
            url: p.url.clone(),
            db: p.db,
            readonly: p.readonly,
        })
    }

    pub fn profile_names(&self) -> Vec<String> {
        self.profiles.keys().cloned().collect()
    }
}

/// `$XDG_CONFIG_HOME/redpeek`, falling back to `~/.config/redpeek`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("redpeek"));
    }
    directories::BaseDirs::new().map(|dirs| dirs.home_dir().join(".config").join("redpeek"))
}

pub fn default_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
default_profile = "local"
separator = "/"

[profiles.local]
url = "redis://127.0.0.1:6379"

[profiles.prod]
url = "rediss://prod.example.com:6380"
db = 2
readonly = true
"#;

    #[test]
    fn parses_profiles() {
        let cfg = Config::parse(SAMPLE).unwrap();
        assert_eq!(cfg.separator, "/");
        assert_eq!(cfg.scan_count, 500, "missing fields fall back to defaults");
        let prod = &cfg.profiles["prod"];
        assert_eq!(prod.db, Some(2));
        assert!(prod.readonly);
    }

    #[test]
    fn rejects_unknown_fields() {
        assert!(Config::parse("sepparator = \":\"").is_err());
    }

    #[test]
    fn resolve_precedence() {
        let cfg = Config::parse(SAMPLE).unwrap();

        let t = cfg.resolve(Some("redis://other:1"), None).unwrap();
        assert_eq!(t.url, "redis://other:1");

        let t = cfg.resolve(None, Some("prod")).unwrap();
        assert_eq!(t.name, "prod");
        assert!(t.readonly);

        let t = cfg.resolve(None, None).unwrap();
        assert_eq!(t.name, "local");

        let err = cfg.resolve(None, Some("nope")).unwrap_err();
        assert!(err.to_string().contains("local, prod"));
    }

    #[test]
    fn falls_back_to_localhost() {
        let t = Config::default().resolve(None, None).unwrap();
        assert_eq!(t.url, DEFAULT_URL);
    }

    #[test]
    fn missing_file_is_default() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::load(Some(&dir.path().join("nope.toml"))).unwrap();
        assert_eq!(cfg, Config::default());
    }
}
