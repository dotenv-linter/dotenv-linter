use std::{
    collections::{BTreeSet, HashSet},
    path::PathBuf,
};

use dotenv_analyzer::{LintKind, Settings, Warning};
use dotenv_core::LineEntry;
use dotenv_finder::FileEntry;
use dotenv_schema::DotEnvSchema;

use crate::{
    diff::{DiffFileType, DiffWarning},
    output::{check::CheckOutput, diff::DiffOutput, fix::FixOutput},
};

mod fs_utils;
mod stdin;

pub mod cli;
mod config;
mod diff;
mod output;

pub use diff::{ExcludeFile, ExcludeKey};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct CheckOptions<'a> {
    pub files: Vec<&'a PathBuf>,
    pub ignore_checks: Vec<LintKind>,
    pub exclude: Vec<&'a PathBuf>,
    pub quiet: bool,
    pub recursive: bool,
    pub schema: Option<DotEnvSchema>,
}

pub fn check(opts: &CheckOptions, current_dir: &PathBuf, settings: &Settings<'_>) -> usize {
    let files = dotenv_finder::FinderBuilder::new(current_dir)
        .with_paths(&opts.files)
        .exclude(&opts.exclude)
        .recursive(opts.recursive)
        .build()
        .find()
        .into_iter()
        .collect();

    check_files(
        files,
        &opts.ignore_checks,
        opts.quiet,
        opts.schema.as_ref(),
        settings,
    )
}

pub(crate) fn check_stdin(
    content: &str,
    ignore_checks: &[LintKind],
    quiet: bool,
    schema: Option<&DotEnvSchema>,
    settings: &Settings<'_>,
) -> usize {
    let lines = dotenv_finder::parse(content);
    let file = FileEntry {
        path: PathBuf::from(crate::stdin::STDIN_DISPLAY_NAME),
        file_name: crate::stdin::STDIN_DISPLAY_NAME.to_string(),
        total_lines: lines.len(),
    };

    check_files(vec![(file, lines)], ignore_checks, quiet, schema, settings)
}

fn check_files(
    files: Vec<(FileEntry, Vec<LineEntry>)>,
    ignore_checks: &[LintKind],
    quiet: bool,
    schema: Option<&DotEnvSchema>,
    settings: &Settings<'_>,
) -> usize {
    let output = CheckOutput::new(quiet);

    if files.is_empty() {
        output.print_nothing_to_check();
        return 0;
    }

    let output = output.files_count(files.len());

    let warnings_count = files
        .into_iter()
        .enumerate()
        .fold(0, |acc, (index, (fe, lines))| {
            output.print_processing_info(&fe);

            let warnings = dotenv_analyzer::check(&lines, ignore_checks, schema, settings);
            output.print_warnings(&fe, &warnings, index);
            acc + warnings.len()
        });

    output.print_total(warnings_count);
    warnings_count
}

pub struct FixOptions<'a> {
    pub files: Vec<&'a PathBuf>,
    pub ignore_checks: Vec<LintKind>,
    pub exclude: Vec<&'a PathBuf>,
    pub quiet: bool,
    pub recursive: bool,
    pub no_backup: bool,
    pub dry_run: bool,
}

pub fn fix(opts: &FixOptions, current_dir: &PathBuf, settings: &Settings<'_>) -> Result<usize> {
    let files = dotenv_finder::FinderBuilder::new(current_dir)
        .with_paths(&opts.files)
        .exclude(&opts.exclude)
        .recursive(opts.recursive)
        .build()
        .find();

    let output = FixOutput::stdout(opts.quiet);

    if files.is_empty() {
        output.print_nothing_to_fix();
        return Ok(0);
    }

    let output = output.files_count(files.len());

    let mut warnings_count = 0;
    let mut unfixed_count = 0;
    for (index, (fe, mut lines)) in files.into_iter().enumerate() {
        output.print_processing_info(&fe);

        let fixed = fix_lines(fe, &mut lines, &opts.ignore_checks, settings);
        if fixed.warnings.is_empty() {
            continue;
        }

        if !fixed.remaining.is_empty() {
            output.print_not_all_warnings_fixed();
        }

        if opts.dry_run {
            output.print_dry_run(&lines);
        } else if fixed.changed {
            let should_backup = !opts.no_backup;
            // create backup copy unless user specifies not to
            if should_backup {
                let backup_file = fs_utils::backup_file(&fixed.file)?;
                output.print_backup(&backup_file);
            }

            // write corrected file
            std::fs::write(&fixed.file.path, &fixed.content)?;
        }

        output.print_warnings(&fixed.file, &fixed.warnings, index);
        warnings_count += fixed.warnings.len();
        unfixed_count += fixed.remaining.len();
    }

    output.print_total(warnings_count, unfixed_count);
    Ok(unfixed_count)
}

/// Fixes content read from standard input.
///
/// The fixed content is written to STDOUT so the command can be used as a
/// filter, while diagnostics are written to STDERR.
pub(crate) fn fix_stdin(
    content: &str,
    ignore_checks: &[LintKind],
    quiet: bool,
    settings: &Settings<'_>,
) -> usize {
    let mut lines = dotenv_finder::parse(content);
    let file = FileEntry {
        path: PathBuf::from(crate::stdin::STDIN_DISPLAY_NAME),
        file_name: crate::stdin::STDIN_DISPLAY_NAME.to_string(),
        total_lines: lines.len(),
    };

    let output = FixOutput::stderr(quiet).files_count(1);
    output.print_processing_info(&file);

    let fixed = fix_lines(file, &mut lines, ignore_checks, settings);

    if !fixed.remaining.is_empty() {
        output.print_not_all_warnings_fixed();
    }

    if !quiet {
        output.print_warnings(&fixed.file, &fixed.warnings, 0);
        output.print_total(fixed.warnings.len(), fixed.remaining.len());
    }

    print!("{}", fixed.content);
    fixed.remaining.len()
}

struct FixedFile {
    file: FileEntry,
    warnings: Vec<Warning>,
    remaining: Vec<Warning>,
    content: String,
    changed: bool,
}

fn fix_lines(
    file: FileEntry,
    lines: &mut Vec<LineEntry>,
    ignore_checks: &[LintKind],
    settings: &Settings<'_>,
) -> FixedFile {
    let warnings = dotenv_analyzer::check(lines, ignore_checks, None, settings);
    let original_content = file_content(lines);

    if !warnings.is_empty() {
        let _ = dotenv_analyzer::fix(&warnings, lines, ignore_checks, settings);
    }

    let content = file_content(lines);
    let changed = original_content != content;

    // Re-check the content that is going to be written, so warnings that
    // are still present after a partial fix are reported honestly.
    let remaining = if warnings.is_empty() {
        Vec::new()
    } else if changed {
        dotenv_analyzer::check(
            &dotenv_finder::parse(&content),
            ignore_checks,
            None,
            settings,
        )
    } else {
        // Nothing is going to be written, so the file keeps its warnings.
        warnings.clone()
    };

    FixedFile {
        file,
        warnings,
        remaining,
        content,
        changed,
    }
}

/// Serializes line entries into the content of a dotenv file.
///
/// The parser adds a synthetic `"\n"` entry at the end when the file ends
/// with a newline. It is not written separately, because a newline is already
/// added after every preceding line. A real last line (a file without a
/// trailing newline) is written as is.
fn file_content(lines: &[LineEntry]) -> String {
    let Some((last, rest)) = lines.split_last() else {
        return String::new();
    };

    let mut content = String::new();
    for line in rest {
        content.push_str(&line.raw_string);
        content.push('\n');
    }

    if last.raw_string != "\n" {
        content.push_str(&last.raw_string);
    }

    content
}

pub struct DiffOptions<'a> {
    pub files: Vec<&'a PathBuf>,
    pub exclude: Vec<&'a PathBuf>,
    pub quiet: bool,
    pub verbose: bool,
    pub exclude_files: &'a [ExcludeFile],
    pub exclude_keys: &'a [ExcludeKey],
}

// Compares if different environment files contains the same variables and returns warnings if not
pub fn diff(opts: &DiffOptions, current_dir: &PathBuf) -> Result<usize> {
    let files: Vec<_> = dotenv_finder::FinderBuilder::new(current_dir)
        .with_paths(&opts.files)
        .exclude(&opts.exclude)
        .build()
        .find()
        .into_iter()
        .filter(|(file, _)| {
            !opts
                .exclude_files
                .iter()
                .any(|exclude| exclude.matches_path(&file.path, current_dir))
        })
        .collect();
    let output = DiffOutput::new(opts.quiet, opts.verbose);

    if files.len() < 2 {
        output.print_nothing_to_compare();
        return Ok(0);
    }

    // Create DiffFileType structures for each file
    let mut all_keys: HashSet<String> = HashSet::new();
    let mut ignored_keys: HashSet<String> = HashSet::new();
    let mut files_to_compare: Vec<DiffFileType> = Vec::new();
    for (fe, lines) in files {
        output.print_processing_info(&fe);

        let file_excludes: Vec<_> = opts
            .exclude_keys
            .iter()
            .filter(|exclude| exclude.matches_path(&fe.path, current_dir))
            .collect();
        let mut keys: Vec<String> = Vec::new();
        let mut file_ignored_keys: BTreeSet<String> = BTreeSet::new();

        for line in lines {
            if let Some(key) = line.get_key() {
                let key = key.to_string();

                if file_excludes
                    .iter()
                    .any(|exclude| exclude.matches_key(&key))
                {
                    ignored_keys.insert(key.clone());
                    file_ignored_keys.insert(key.clone());
                }

                all_keys.insert(key.clone());
                keys.push(key);
            }
        }

        output.print_ignored_keys(&fe.path, &file_ignored_keys);

        let file_to_compare: DiffFileType = DiffFileType::new(fe.path, keys);

        files_to_compare.push(file_to_compare);
    }

    // Create warnings if any file misses any key
    let mut warnings: Vec<DiffWarning> = Vec::new();
    for file in files_to_compare {
        let missing_keys: Vec<_> = all_keys
            .iter()
            .filter(|key| !ignored_keys.contains(*key))
            .filter(|key| !file.keys().contains(key))
            .map(|key| key.to_owned())
            .collect();

        if !missing_keys.is_empty() {
            let warning = DiffWarning::new(file.path().clone(), missing_keys);

            warnings.push(warning)
        }
    }

    // Create success message if no warnings found.
    if warnings.is_empty() {
        output.print_no_difference_found();
        return Ok(0);
    }

    output.print_warnings(&warnings);
    Ok(warnings.len())
}

/// Checks for updates and prints information about the new version to `STDOUT`
#[cfg(feature = "update-informer")]
pub(crate) fn check_for_updates() {
    use colored::*;
    use update_informer::{Check, registry};

    let pkg_name = env!("CARGO_PKG_NAME");
    #[cfg(not(feature = "stub_check_version"))]
    let current_version = env!("CARGO_PKG_VERSION");
    #[cfg(feature = "stub_check_version")]
    let current_version = "3.0.0";

    #[cfg(not(feature = "stub_check_version"))]
    let informer = update_informer::new(registry::Crates, pkg_name, current_version);
    #[cfg(feature = "stub_check_version")]
    let informer = update_informer::fake(registry::Crates, pkg_name, current_version, "3.1.1");

    if let Ok(Some(version)) = informer.check_version() {
        let msg = format!(
            "A new release of {pkg_name} is available: v{current_version} -> {new_version}",
            pkg_name = pkg_name.italic().cyan(),
            current_version = current_version,
            new_version = version.to_string().green()
        );

        let release_url =
            format!("https://github.com/{pkg_name}/{pkg_name}/releases/tag/{version}").yellow();

        println!("\n{msg}\n{release_url}");
    }
}
