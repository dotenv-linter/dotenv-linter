use std::path::{Path, PathBuf};

use glob::{MatchOptions, Pattern};
use regex::Regex;

const MATCH_OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

#[derive(Debug)]
struct PathPattern(Pattern);

impl PathPattern {
    fn new(pattern: &str) -> Result<Self, String> {
        Pattern::new(pattern)
            .map(Self)
            .map_err(|err| format!("invalid path pattern {pattern:?}: {err}"))
    }

    fn matches(&self, path: &Path, current_dir: &Path) -> bool {
        if self.matches_str(path) {
            return true;
        }

        let absolute = current_dir.join(path);
        if self.matches_str(&absolute) {
            return true;
        }

        absolute
            .canonicalize()
            .is_ok_and(|path| self.matches_str(&path))
    }

    fn matches_str(&self, path: &Path) -> bool {
        let Some(path) = path.to_str() else {
            return false;
        };
        let path = path.replace('\\', "/");

        self.0.matches_with(&path, MATCH_OPTIONS)
    }
}

/// A glob that excludes a whole file from the `diff` command.
#[derive(Debug)]
pub struct ExcludeFile {
    path: PathPattern,
}

impl ExcludeFile {
    pub fn new(path: &str) -> Result<Self, String> {
        Ok(Self {
            path: PathPattern::new(path)?,
        })
    }

    /// Checks the path against the glob, both as given and as an absolute path.
    pub fn matches_path(&self, path: &Path, current_dir: &Path) -> bool {
        self.path.matches(path, current_dir)
    }
}

/// A file-scoped list of keys excluded from the `diff` command.
#[derive(Debug)]
pub struct ExcludeKey {
    path: PathPattern,
    keys: Vec<Regex>,
}

impl ExcludeKey {
    pub fn new(path: &str, keys: &[String]) -> Result<Self, String> {
        let path = PathPattern::new(path)?;
        let keys = keys
            .iter()
            .map(|key| {
                let pattern = format!("^(?:{key})$");
                Regex::new(&pattern).map_err(|err| format!("invalid key pattern {key:?}: {err}"))
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self { path, keys })
    }

    /// Checks the path against the glob, both as given and as an absolute path.
    pub fn matches_path(&self, path: &Path, current_dir: &Path) -> bool {
        self.path.matches(path, current_dir)
    }

    /// Checks the key against the configured regexes.
    pub fn matches_key(&self, key: &str) -> bool {
        self.keys.iter().any(|pattern| pattern.is_match(key))
    }
}

// A structure used to compare environment files
pub struct DiffFileType {
    path: PathBuf,
    keys: Vec<String>,
}

impl DiffFileType {
    pub fn new(path: PathBuf, keys: Vec<String>) -> Self {
        Self { path, keys }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn keys(&self) -> &[String] {
        &self.keys
    }
}

pub struct DiffWarning {
    path: PathBuf,
    missing_keys: Vec<String>,
}

impl DiffWarning {
    pub fn new(path: PathBuf, missing_keys: Vec<String>) -> Self {
        Self { path, missing_keys }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn missing_keys(&self) -> &[String] {
        &self.missing_keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| key.to_string()).collect()
    }

    #[test]
    fn file_exclude_matches_relative_and_absolute_paths() {
        let current_dir = Path::new("/project");
        let relative = ExcludeFile::new(".env.local").expect("relative path");
        let absolute = ExcludeFile::new("/project/.env.local").expect("absolute path");

        assert!(relative.matches_path(Path::new(".env.local"), current_dir));
        assert!(absolute.matches_path(Path::new(".env.local"), current_dir));
    }

    #[test]
    fn file_exclude_matches_recursive_glob() {
        let current_dir = Path::new("/project");
        let exclude = ExcludeFile::new("environments/**/.env").expect("recursive glob");

        assert!(exclude.matches_path(Path::new("environments/prod/.env"), current_dir));
        assert!(!exclude.matches_path(Path::new("other/prod/.env"), current_dir));
    }

    #[test]
    fn key_exclude_matches_path_and_whole_key() {
        let current_dir = Path::new("/project");
        let exclude =
            ExcludeKey::new(".env.staging", &keys(&["FOO", "^MOCK_.*$"])).expect("valid patterns");

        assert!(exclude.matches_path(Path::new(".env.staging"), current_dir));
        assert!(!exclude.matches_path(Path::new(".env.prod"), current_dir));
        assert!(exclude.matches_key("FOO"));
        assert!(exclude.matches_key("MOCK_API"));
        assert!(!exclude.matches_key("MY_FOO"));
    }

    #[test]
    fn rejects_invalid_patterns() {
        assert!(
            ExcludeFile::new("[")
                .expect_err("invalid glob must fail")
                .contains("invalid path pattern")
        );
        assert!(
            ExcludeKey::new(".env", &keys(&["("]))
                .expect_err("invalid regex must fail")
                .contains("invalid key pattern")
        );
    }
}
