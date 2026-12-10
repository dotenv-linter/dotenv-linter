use std::path::Path;

use crate::{Result, config::FILE_NAME};

const DEFAULT_CONFIG: &str = include_str!("default_config.toml");

/// Generates a default config in `current_dir`.
///
/// An existing config is only replaced when `force` is set, so a mistakenly
/// repeated `init` cannot discard the user's settings.
pub(crate) fn run(current_dir: &Path, force: bool, quiet: bool) -> Result<i32> {
    let path = current_dir.join(FILE_NAME);

    if path.exists() && !force {
        return Err(format!(
            "{} already exists (use --force to overwrite)",
            path.display()
        )
        .into());
    }

    std::fs::write(&path, DEFAULT_CONFIG)
        .map_err(|err| format!("failed to write {}: {err}", path.display()))?;

    if !quiet {
        println!("Created {}", path.display());
    }

    Ok(0)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;
    use crate::config;

    #[test]
    fn default_config_is_valid() {
        let dir = tempdir().expect("create tempdir");
        std::fs::write(dir.path().join(FILE_NAME), DEFAULT_CONFIG).expect("write config");

        config::load(None, dir.path()).expect("generated config must be valid");
    }
}
