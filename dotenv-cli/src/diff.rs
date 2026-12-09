use std::{
    fmt,
    path::{Path, PathBuf},
};

use glob::{MatchOptions, Pattern};
use regex::Regex;

const MATCH_OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

#[derive(Debug)]
pub enum ExcludeError {
    InvalidPathPattern {
        pattern: String,
        source: glob::PatternError,
    },
    InvalidKeyPattern {
        pattern: String,
        source: regex::Error,
    },
}

impl fmt::Display for ExcludeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPathPattern { pattern, source } => {
                write!(f, "invalid path pattern {pattern:?}: {source}")
            }
            Self::InvalidKeyPattern { pattern, source } => {
                write!(f, "invalid key pattern {pattern:?}: {source}")
            }
        }
    }
}

impl std::error::Error for ExcludeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidPathPattern { source, .. } => Some(source),
            Self::InvalidKeyPattern { source, .. } => Some(source),
        }
    }
}

#[derive(Clone, Debug)]
struct PathPattern(Pattern);

impl PathPattern {
    fn new(pattern: &str) -> Result<Self, ExcludeError> {
        Pattern::new(pattern)
            .map(Self)
            .map_err(|source| ExcludeError::InvalidPathPattern {
                pattern: pattern.to_owned(),
                source,
            })
    }

    /// Checks whether the glob matches a file path.
    ///
    /// The path is tried as given, then joined with the current directory, and
    /// finally canonicalized. The last step handles symlinks and `..`.
    fn matches(&self, path: &Path, current_dir: &Path) -> bool {
        // Most config patterns are relative to the current directory.
        if self.matches_str(path) {
            return true;
        }

        // Also support absolute patterns and paths that only match after
        // being joined with the current directory.
        let absolute = current_dir.join(path);
        if self.matches_str(&absolute) {
            return true;
        }

        // Match the real path too, resolving symlinks and `..`.
        absolute
            .canonicalize()
            .is_ok_and(|path| self.matches_str(&path))
    }

    /// Matches a path against the glob as a string.
    ///
    /// Non-UTF-8 paths cannot be matched by the `glob` crate and are ignored.
    fn matches_str(&self, path: &Path) -> bool {
        let Some(path) = path.to_str() else {
            return false;
        };
        // `glob` matches strings, while Windows paths use `\` as a separator.
        let path = path.replace('\\', "/");

        self.0.matches_with(&path, MATCH_OPTIONS)
    }
}

#[derive(Clone, Debug)]
enum PathMatcher {
    Glob(PathPattern),
    Exact(PathBuf),
}

/// A path excluded from the `diff` command.
///
/// Config entries are glob patterns. Entries from the command line are exact
/// paths, and a directory also excludes everything inside it.
#[derive(Clone, Debug)]
pub struct ExcludeFile {
    matcher: PathMatcher,
}

impl ExcludeFile {
    /// Builds a glob-pattern matcher for `[diff].exclude` entries.
    pub fn glob(pattern: &str) -> Result<Self, ExcludeError> {
        Ok(Self {
            matcher: PathMatcher::Glob(PathPattern::new(pattern)?),
        })
    }

    /// Builds an exact-path matcher for a path passed via `--exclude`.
    pub fn exact(path: &Path, current_dir: &Path) -> Self {
        let absolute = current_dir.join(path);
        let path = absolute.canonicalize().unwrap_or(absolute);

        Self {
            matcher: PathMatcher::Exact(path),
        }
    }

    /// Checks the path against the matcher, both as given and as an absolute path.
    pub fn matches_path(&self, path: &Path, current_dir: &Path) -> bool {
        match &self.matcher {
            PathMatcher::Glob(pattern) => pattern.matches(path, current_dir),
            PathMatcher::Exact(exact) => {
                let absolute = current_dir.join(path);

                [
                    Some(path.to_path_buf()),
                    Some(absolute.clone()),
                    absolute.canonicalize().ok(),
                ]
                .into_iter()
                .flatten()
                .any(|candidate| candidate.starts_with(exact))
            }
        }
    }
}

/// A file-scoped list of keys excluded from the `diff` command.
#[derive(Debug)]
pub struct ExcludeKey {
    path: PathPattern,
    keys: Vec<Regex>,
}

impl ExcludeKey {
    pub fn new(path: &str, keys: &[String]) -> Result<Self, ExcludeError> {
        let path = PathPattern::new(path)?;
        let keys = keys
            .iter()
            .map(|key| {
                let pattern = format!("^(?:{key})$");
                Regex::new(&pattern).map_err(|source| ExcludeError::InvalidKeyPattern {
                    pattern: key.to_owned(),
                    source,
                })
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
        let relative = ExcludeFile::glob(".env.local").expect("relative path");
        let absolute = ExcludeFile::glob("/project/.env.local").expect("absolute path");

        assert!(relative.matches_path(Path::new(".env.local"), current_dir));
        assert!(absolute.matches_path(Path::new(".env.local"), current_dir));
    }

    #[test]
    fn file_exclude_matches_recursive_glob() {
        let current_dir = Path::new("/project");
        let exclude = ExcludeFile::glob("environments/**/.env").expect("recursive glob");

        assert!(exclude.matches_path(Path::new("environments/prod/.env"), current_dir));
        assert!(!exclude.matches_path(Path::new("other/prod/.env"), current_dir));
    }

    #[test]
    fn exact_exclude_matches_file_and_directory() {
        let current_dir = Path::new("/project");
        let file = ExcludeFile::exact(Path::new("/project/.env.local"), current_dir);
        let dir = ExcludeFile::exact(Path::new("/project/vendor"), current_dir);
        let relative_dir = ExcludeFile::exact(Path::new("vendor"), current_dir);
        let glob_like = ExcludeFile::exact(Path::new("/project/.env*"), current_dir);

        assert!(file.matches_path(Path::new(".env.local"), current_dir));
        assert!(!file.matches_path(Path::new(".env.local.example"), current_dir));

        assert!(dir.matches_path(Path::new("vendor/.env"), current_dir));
        assert!(!dir.matches_path(Path::new("vendor2/.env"), current_dir));
        assert!(relative_dir.matches_path(Path::new("vendor/.env"), current_dir));

        assert!(!glob_like.matches_path(Path::new(".env.local"), current_dir));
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
        let err = ExcludeFile::glob("[").expect_err("invalid glob must fail");
        assert!(matches!(err, ExcludeError::InvalidPathPattern { .. }));
        assert!(err.to_string().contains("invalid path pattern"));

        let err = ExcludeKey::new(".env", &keys(&["("])).expect_err("invalid regex must fail");
        assert!(matches!(err, ExcludeError::InvalidKeyPattern { .. }));
        assert!(err.to_string().contains("invalid key pattern"));
    }
}
