use std::{fs, path::Path};

use dotenv_analyzer::Settings;
use serde::Deserialize;

use crate::{
    Result,
    diff::{ExcludeFile, ExcludeKey},
};

const FILE_NAME: &str = "dotenv-linter.toml";
const SUPPORTED_VERSION: u8 = 1;

#[derive(Debug, Deserialize)]
#[serde(try_from = "RawConfig")]
pub struct Config {
    version: u8,
    checks: Checks,
    diff: DiffConfig,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct RawConfig {
    version: u8,
    #[serde(default)]
    checks: Checks,
    #[serde(default)]
    diff: RawDiff,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct RawDiff {
    #[serde(default)]
    exclude_files: Vec<String>,
    #[serde(default)]
    exclude_keys: Vec<RawExcludeKey>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct RawExcludeKey {
    path: String,
    keys: Vec<String>,
}

#[derive(Debug)]
struct DiffConfig {
    exclude_files: Vec<ExcludeFile>,
    exclude_keys: Vec<ExcludeKey>,
}

impl TryFrom<RawConfig> for Config {
    type Error = String;

    fn try_from(raw: RawConfig) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            version: raw.version,
            checks: raw.checks,
            diff: raw.diff.try_into()?,
        })
    }
}

impl TryFrom<RawDiff> for DiffConfig {
    type Error = String;

    fn try_from(raw: RawDiff) -> std::result::Result<Self, Self::Error> {
        let exclude_files = raw
            .exclude_files
            .iter()
            .map(|path| ExcludeFile::new(path))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let exclude_keys = raw
            .exclude_keys
            .into_iter()
            .map(ExcludeKey::try_from)
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Self {
            exclude_files,
            exclude_keys,
        })
    }
}

impl TryFrom<RawExcludeKey> for ExcludeKey {
    type Error = String;

    fn try_from(raw: RawExcludeKey) -> std::result::Result<Self, Self::Error> {
        Self::new(&raw.path, &raw.keys)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Checks {
    #[serde(default)]
    incorrect_delimiter: IncorrectDelimiter,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct IncorrectDelimiter {
    #[serde(default)]
    extra_chars: Vec<char>,
}

impl Config {
    pub(crate) fn incorrect_delimiter_extra_chars(&self) -> &[char] {
        &self.checks.incorrect_delimiter.extra_chars
    }

    pub(crate) fn exclude_files(&self) -> &[ExcludeFile] {
        &self.diff.exclude_files
    }

    pub(crate) fn exclude_keys(&self) -> &[ExcludeKey] {
        &self.diff.exclude_keys
    }
}

impl<'a> From<&'a Config> for Settings<'a> {
    fn from(config: &'a Config) -> Self {
        Self {
            incorrect_delimiter_extra_chars: config.incorrect_delimiter_extra_chars(),
        }
    }
}

/// Loads and validates the config.
///
/// Without an explicit path, `dotenv-linter.toml` is read from `current_dir`
/// only. A missing default config is not an error and returns `None`.
pub fn load(path: Option<&Path>, current_dir: &Path) -> Result<Option<Config>> {
    let path = match path {
        Some(path) => path.to_path_buf(),
        None => {
            let path = current_dir.join(FILE_NAME);
            if !path.is_file() {
                return Ok(None);
            }
            path
        }
    };

    load_file(&path).map(Some)
}

fn load_file(path: &Path) -> Result<Config> {
    let content = fs::read_to_string(path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;

    let config: Config = toml::from_str(&content)
        .map_err(|err| format!("invalid config {}: {err}", path.display()))?;

    match config.version {
        SUPPORTED_VERSION => Ok(config),
        version => Err(format!(
            "unsupported config version {version} in {} (this build supports version {SUPPORTED_VERSION})",
            path.display()
        )
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    fn write_config(dir: &Path, content: &str) -> std::path::PathBuf {
        let path = dir.join(FILE_NAME);
        fs::write(&path, content).expect("write config");
        path
    }

    #[test]
    fn no_config_is_ok() {
        let dir = tempdir().expect("create tempdir");

        let config = load(None, dir.path()).expect("missing config must be allowed");

        assert!(config.is_none());
    }

    #[test]
    fn loads_supported_version() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 1\n");

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert_eq!(config.version, SUPPORTED_VERSION);
    }

    #[test]
    fn loads_incorrect_delimiter_extra_chars() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            "version = 1\n[checks.incorrect-delimiter]\nextra-chars = [\".\", \"-\"]\n",
        );

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert_eq!(
            config.incorrect_delimiter_extra_chars(),
            &['.', '-'],
            "extra chars must be loaded"
        );
    }

    #[test]
    fn incorrect_delimiter_is_optional() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 1\n");

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert!(
            config.incorrect_delimiter_extra_chars().is_empty(),
            "extra chars must be empty by default"
        );
    }

    #[test]
    fn rejects_multi_character_extra_char() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            "version = 1\n[checks.incorrect-delimiter]\nextra-chars = [\"..\"]\n",
        );

        let err = load(None, dir.path()).expect_err("multi-character value must fail");

        assert!(err.to_string().contains("invalid config"), "{err}");
    }

    #[test]
    fn does_not_search_parent_directories() {
        let dir = tempdir().expect("create tempdir");
        let nested = dir.path().join("nested");
        fs::create_dir(&nested).expect("create nested dir");
        write_config(dir.path(), "version = 2\n");

        let config = load(None, &nested).expect("parent config must be ignored");

        assert!(config.is_none());
    }

    #[test]
    fn loads_explicit_config() {
        let dir = tempdir().expect("create tempdir");
        let nested = dir.path().join("nested");
        fs::create_dir(&nested).expect("create nested dir");
        let config_path = write_config(dir.path(), "version = 1\n");

        let config = load(Some(&config_path), &nested)
            .expect("explicit config must be loaded")
            .expect("config must be present");

        assert_eq!(config.version, SUPPORTED_VERSION);
    }

    #[test]
    fn missing_explicit_config_fails() {
        let dir = tempdir().expect("create tempdir");
        let missing = dir.path().join("missing.toml");

        let err = load(Some(&missing), dir.path()).expect_err("missing config must fail");

        assert!(err.to_string().contains("failed to read"), "{err}");
    }

    #[test]
    fn rejects_missing_version() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "");

        let err = load(None, dir.path()).expect_err("missing version must fail");

        assert!(err.to_string().contains("version"), "{err}");
    }

    #[test]
    fn rejects_unsupported_version() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 2\n");

        let err = load(None, dir.path()).expect_err("unsupported version must fail");

        assert!(
            err.to_string().contains("unsupported config version 2"),
            "{err}"
        );
    }

    #[test]
    fn rejects_unknown_field() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 1\nunknown = true\n");

        let err = load(None, dir.path()).expect_err("unknown field must fail");

        assert!(err.to_string().contains("unknown"), "{err}");
    }

    #[test]
    fn loads_diff_excludes() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            r#"version = 1

[diff]
exclude-files = [".env.local"]

[[diff.exclude-keys]]
path = ".env.staging"
keys = ["EXCLUDED_1", "^EXCLUDED_.*$"]
"#,
        );

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert_eq!(config.exclude_files().len(), 1);
        assert!(config.exclude_files()[0].matches_path(Path::new(".env.local"), dir.path()));

        assert_eq!(config.exclude_keys().len(), 1);
        assert!(config.exclude_keys()[0].matches_path(Path::new(".env.staging"), dir.path()));
        assert!(config.exclude_keys()[0].matches_key("EXCLUDED_1"));
        assert!(config.exclude_keys()[0].matches_key("EXCLUDED_OTHER"));
    }

    #[test]
    fn diff_excludes_are_optional() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 1\n");

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert!(config.exclude_files().is_empty());
        assert!(config.exclude_keys().is_empty());
    }

    #[test]
    fn rejects_invalid_exclude_patterns() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            "version = 1\n\n[diff]\nexclude-files = [\"[\"]\n",
        );

        let err = load(None, dir.path()).expect_err("invalid glob must fail");
        assert!(err.to_string().contains("invalid path pattern"), "{err}");

        write_config(
            dir.path(),
            "version = 1\n\n[[diff.exclude-keys]]\npath = \".env\"\nkeys = [\"(\"]\n",
        );

        let err = load(None, dir.path()).expect_err("invalid regex must fail");
        assert!(err.to_string().contains("invalid key pattern"), "{err}");
    }

    #[test]
    fn rejects_unknown_exclude_field() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            "version = 1\n\n[[diff.exclude-keys]]\npath = \".env\"\nkeys = []\nvalue = \"nope\"\n",
        );

        let err = load(None, dir.path()).expect_err("unknown exclude field must fail");

        assert!(err.to_string().contains("unknown"), "{err}");
    }

    #[test]
    fn rejects_exclude_keys_without_keys() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            "version = 1\n\n[[diff.exclude-keys]]\npath = \".env\"\n",
        );

        let err = load(None, dir.path()).expect_err("missing keys must fail");

        assert!(err.to_string().contains("keys"), "{err}");
    }
}
