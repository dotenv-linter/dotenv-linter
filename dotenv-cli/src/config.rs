use std::{
    fs,
    path::{Path, PathBuf},
};

use dotenv_analyzer::{LintKind, Settings};
use serde::{Deserialize, Deserializer};

use crate::{
    Result,
    diff::{ExcludeError, ExcludeFile, ExcludeKey},
};

pub(crate) const FILE_NAME: &str = "dotenv-linter.toml";
const SUPPORTED_VERSION: u8 = 1;

#[derive(Debug)]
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
    exclude: Vec<String>,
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
    exclude: Vec<ExcludeFile>,
    exclude_keys: Vec<ExcludeKey>,
}

impl TryFrom<(RawConfig, &Path)> for Config {
    type Error = ExcludeError;

    fn try_from((raw, base_dir): (RawConfig, &Path)) -> std::result::Result<Self, Self::Error> {
        Ok(Self {
            version: raw.version,
            checks: raw.checks,
            diff: (raw.diff, base_dir).try_into()?,
        })
    }
}

impl TryFrom<(RawDiff, &Path)> for DiffConfig {
    type Error = ExcludeError;

    fn try_from((raw, base_dir): (RawDiff, &Path)) -> std::result::Result<Self, Self::Error> {
        let exclude = raw
            .exclude
            .iter()
            .map(|path| ExcludeFile::glob(path, base_dir))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let exclude_keys = raw
            .exclude_keys
            .into_iter()
            .map(|raw| ExcludeKey::try_from((raw, base_dir)))
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Self {
            exclude,
            exclude_keys,
        })
    }
}

impl TryFrom<(RawExcludeKey, &Path)> for ExcludeKey {
    type Error = ExcludeError;

    fn try_from((raw, base_dir): (RawExcludeKey, &Path)) -> std::result::Result<Self, Self::Error> {
        Self::new(&raw.path, &raw.keys, base_dir)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Checks {
    #[serde(default, deserialize_with = "deserialize_ignore_checks")]
    ignore: Vec<LintKind>,
    #[serde(default)]
    incorrect_delimiter: IncorrectDelimiter,
}

fn deserialize_ignore_checks<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<LintKind>, D::Error>
where
    D: Deserializer<'de>,
{
    let names = Vec::<String>::deserialize(deserializer)?;

    names
        .into_iter()
        .map(|name| {
            name.parse::<LintKind>().map_err(|()| {
                let expected = LintKind::ALL
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");

                serde::de::Error::custom(format!(
                    "unknown check {name:?}; expected one of: {expected}"
                ))
            })
        })
        .collect()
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

    pub(crate) fn ignore_checks(&self) -> &[LintKind] {
        &self.checks.ignore
    }

    pub(crate) fn exclude(&self) -> &[ExcludeFile] {
        &self.diff.exclude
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

    let base_dir = config_base_dir(&path, current_dir);

    load_file(&path, &base_dir).map(Some)
}

/// Returns the directory the config file paths are resolved against.
fn config_base_dir(path: &Path, current_dir: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            if parent.is_absolute() {
                parent.to_path_buf()
            } else {
                current_dir.join(parent)
            }
        }
        _ => current_dir.to_path_buf(),
    }
}

fn load_file(path: &Path, base_dir: &Path) -> Result<Config> {
    let content = fs::read_to_string(path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;

    let raw: RawConfig = toml::from_str(&content)
        .map_err(|err| format!("invalid config {}: {err}", path.display()))?;
    let config: Config = (raw, base_dir)
        .try_into()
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
    fn loads_ignore_checks() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            "version = 1\n[checks]\nignore = [\"LowercaseKey\", \"UnorderedKey\"]\n",
        );

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert_eq!(
            config.ignore_checks(),
            &[LintKind::LowercaseKey, LintKind::UnorderedKey],
            "ignored checks must be loaded"
        );
    }

    #[test]
    fn ignore_checks_are_optional() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 1\n");

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert!(
            config.ignore_checks().is_empty(),
            "ignored checks must be empty by default"
        );
    }

    #[test]
    fn rejects_unknown_check() {
        let dir = tempdir().expect("create tempdir");
        write_config(
            dir.path(),
            "version = 1\n[checks]\nignore = [\"FooBarLint\"]\n",
        );

        let err = load(None, dir.path()).expect_err("unknown check must fail");

        assert!(err.to_string().contains("unknown check"), "{err}");
        assert!(err.to_string().contains("FooBarLint"), "{err}");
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
exclude = [".env.local"]

[[diff.exclude-keys]]
path = ".env.staging"
keys = ["EXCLUDED_1", "^EXCLUDED_.*$"]
"#,
        );

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert_eq!(config.exclude().len(), 1);
        assert!(config.exclude()[0].matches_path(Path::new(".env.local"), dir.path()));

        assert_eq!(config.exclude_keys().len(), 1);
        assert!(config.exclude_keys()[0].matches_path(Path::new(".env.staging"), dir.path()));
        assert!(config.exclude_keys()[0].matches_key("EXCLUDED_1"));
        assert!(config.exclude_keys()[0].matches_key("EXCLUDED_OTHER"));
    }

    #[test]
    fn resolves_config_paths_relative_to_the_config_file() {
        let dir = tempdir().expect("create tempdir");
        let config_dir = dir.path().join("config");
        fs::create_dir(&config_dir).expect("create config dir");
        let config_path = config_dir.join(FILE_NAME);
        fs::write(
            &config_path,
            r#"version = 1

[diff]
exclude = ["../.env.local"]

[[diff.exclude-keys]]
path = "../.env.staging"
keys = ["MOCK_API"]
"#,
        )
        .expect("write config");

        let config = load(Some(&config_path), dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert!(config.exclude()[0].matches_path(Path::new(".env.local"), dir.path()));
        assert!(!config.exclude()[0].matches_path(Path::new("config/.env.local"), dir.path()));

        assert!(config.exclude_keys()[0].matches_path(Path::new(".env.staging"), dir.path()));
        assert!(config.exclude_keys()[0].matches_key("MOCK_API"));
    }

    #[test]
    fn diff_excludes_are_optional() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 1\n");

        let config = load(None, dir.path())
            .expect("valid config must be allowed")
            .expect("config must be present");

        assert!(config.exclude().is_empty());
        assert!(config.exclude_keys().is_empty());
    }

    #[test]
    fn rejects_invalid_exclude_patterns() {
        let dir = tempdir().expect("create tempdir");
        write_config(dir.path(), "version = 1\n\n[diff]\nexclude = [\"[\"]\n");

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
