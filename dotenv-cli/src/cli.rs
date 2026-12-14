use std::path::PathBuf;

use clap::{Args, CommandFactory, Parser, Subcommand};
use dotenv_analyzer::{LintKind, Settings};
use dotenv_schema::DotEnvSchema;

use crate::{CheckOptions, DiffOptions, ExcludeFile, FixOptions, Result, config::Config};

const HELP_TEMPLATE: &str = "
{before-help}{name} {version}
{author-with-newline}{about-with-newline}
{usage-heading} {usage}

{all-args}{after-help}
";

#[derive(Parser)]
#[command(
    version,
    about,
    author,
    help_template = HELP_TEMPLATE,
    styles = clap::builder::Styles::styled()
        .header(clap::builder::styling::AnsiColor::Yellow.on_default())
        .usage(clap::builder::styling::AnsiColor::Yellow.on_default())
        .literal(clap::builder::styling::AnsiColor::Cyan.on_default())
        .placeholder(clap::builder::styling::AnsiColor::Blue.on_default())
        .context(clap::builder::styling::AnsiColor::Green.on_default())
)]
struct Cli {
    #[command(subcommand)]
    command: Command,

    /// Switch to plain text output without colors
    #[arg(long, global = true)]
    plain: bool,

    /// Display only critical results, suppressing extra details
    #[arg(short, long, global = true)]
    quiet: bool,

    /// Path to the config file
    #[arg(long, global = true, value_name = "PATH", env = "DOTENV_LINTER_CONFIG")]
    config: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Check .env files for errors such as duplicate keys or invalid syntax
    Check {
        /// .env files or directories to check, or '-' to read from standard input
        #[arg(
            num_args(1..),
            required = true,
        )]
        files: Vec<PathBuf>,

        #[command(flatten)]
        common: CommonArgs,

        /// Schema file to validate .env file contents
        #[arg(short('s'), long, value_name = "PATH")]
        schema: Option<PathBuf>,

        /// Disable checking for application updates
        #[cfg(feature = "update-informer")]
        #[arg(long, env = "DOTENV_LINTER_SKIP_UPDATES")]
        skip_updates: bool,
    },
    /// Automatically fix issues in .env files
    Fix {
        /// .env files or directories to fix (one or more required), or '-' to read from standard input
        #[arg(
            num_args(1..),
            required = true,
        )]
        files: Vec<PathBuf>,

        #[command(flatten)]
        common: CommonArgs,

        /// Prevent creating backups before applying fixes
        #[arg(long)]
        no_backup: bool,

        /// Print fixed .env content to stdout without saving changes
        #[arg(long)]
        dry_run: bool,
    },
    /// Compare .env files to ensure matching key sets
    Diff {
        /// .env files or directories to compare (one or more required)
        #[arg(
            num_args(1..),
            required = true,
        )]
        files: Vec<PathBuf>,

        /// Exact files or directories to exclude from comparison
        #[arg(short = 'e', long, value_name = "PATH")]
        exclude: Vec<PathBuf>,

        /// Display excluded keys and other additional information
        #[arg(short, long)]
        verbose: bool,
    },
    /// Generate a config file in the current directory
    Init {
        /// Overwrite an existing config file
        #[arg(long)]
        force: bool,
    },
}

#[derive(Args)]
struct CommonArgs {
    /// Files or directories to exclude from linting or fixing
    #[arg(short = 'e', long, value_name = "PATH")]
    exclude: Vec<PathBuf>,

    /// Lint checks to bypass
    #[arg(
        short,
        long,
        value_name = "CHECK_NAME",
        value_delimiter = ',',
        env = "DOTENV_LINTER_IGNORE_CHECKS"
    )]
    ignore_checks: Vec<LintKind>,

    /// Recursively scan directories for .env files
    #[arg(short, long)]
    recursive: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Input {
    Stdin,
    Files,
}

fn input_kind(command: &str, files: &[PathBuf]) -> std::result::Result<Input, clap::Error> {
    match files {
        [path] if crate::stdin::is_stdin(path) => Ok(Input::Stdin),
        paths if paths.iter().any(|path| crate::stdin::is_stdin(path)) => Err(usage_error(
            command,
            "standard input ('-') must be the only path",
        )),
        _ => Ok(Input::Files),
    }
}

fn ensure_no_stdin(command: &str, files: &[PathBuf]) -> std::result::Result<(), clap::Error> {
    if files.iter().any(|path| crate::stdin::is_stdin(path)) {
        return Err(usage_error(
            command,
            format!("the {command} command does not support standard input ('-')"),
        ));
    }

    Ok(())
}

fn merge_ignore_checks(config: Option<&Config>, mut cli: Vec<LintKind>) -> Vec<LintKind> {
    if let Some(config) = config {
        cli.extend_from_slice(config.ignore_checks());
    }

    cli
}

fn usage_error(command: &str, message: impl std::fmt::Display) -> clap::Error {
    let message = message.to_string();
    let mut app = Cli::command();

    if let Some(subcommand) = app.find_subcommand_mut(command) {
        return subcommand.error(clap::error::ErrorKind::ArgumentConflict, &message);
    }

    // Fallback to the root usage if the subcommand is unknown, instead of panicking.
    app.error(clap::error::ErrorKind::ArgumentConflict, &message)
}

pub fn run() -> Result<i32> {
    #[cfg(windows)]
    colored::control::set_virtual_terminal(true).ok();

    let cli = Cli::parse();
    let current_dir = std::env::current_dir()?;

    if cli.plain {
        colored::control::set_override(false);
    }

    // `init` creates the config, so it must not require an existing one to load.
    let config = match &cli.command {
        Command::Init { .. } => None,
        _ => crate::config::load(cli.config.as_deref(), &current_dir)?,
    };
    let settings = config.as_ref().map(Settings::from).unwrap_or_default();

    match cli.command {
        Command::Check {
            files,
            common,
            schema,
            #[cfg(feature = "update-informer")]
                skip_updates: not_check_updates,
        } => {
            let mut dotenv_schema = None;
            if let Some(path) = schema {
                dotenv_schema = match DotEnvSchema::load(path) {
                    Ok(schema) => Some(schema),
                    Err(err) => {
                        println!("Error loading schema: {err}");
                        std::process::exit(1);
                    }
                };
            }

            let input = input_kind("check", &files).unwrap_or_else(|err| err.exit());

            if input == Input::Stdin && (!common.exclude.is_empty() || common.recursive) {
                usage_error(
                    "check",
                    "--exclude and --recursive cannot be used with standard input ('-')",
                )
                .exit();
            }

            let ignore_checks = merge_ignore_checks(config.as_ref(), common.ignore_checks);

            let total_warnings = match input {
                Input::Stdin => {
                    let content = crate::stdin::read()?;
                    crate::check_stdin(
                        &content,
                        &ignore_checks,
                        cli.quiet,
                        dotenv_schema.as_ref(),
                        &settings,
                    )
                }
                Input::Files => crate::check(
                    &CheckOptions {
                        files: files.iter().collect(),
                        ignore_checks,
                        exclude: common.exclude.iter().collect(),
                        recursive: common.recursive,
                        quiet: cli.quiet,
                        schema: dotenv_schema,
                    },
                    &current_dir,
                    &settings,
                ),
            };

            #[cfg(feature = "update-informer")]
            if !not_check_updates && !cli.quiet {
                crate::check_for_updates();
            }

            if total_warnings == 0 {
                return Ok(0);
            }
        }
        Command::Fix {
            files,
            common,
            no_backup,
            dry_run,
        } => {
            let input = input_kind("fix", &files).unwrap_or_else(|err| err.exit());

            if input == Input::Stdin && (!common.exclude.is_empty() || common.recursive) {
                usage_error(
                    "fix",
                    "--exclude and --recursive cannot be used with standard input ('-')",
                )
                .exit();
            }

            let ignore_checks = merge_ignore_checks(config.as_ref(), common.ignore_checks);

            let unfixed_warnings = match input {
                Input::Stdin => {
                    let content = crate::stdin::read()?;
                    crate::fix_stdin(&content, &ignore_checks, cli.quiet, &settings)
                }
                Input::Files => crate::fix(
                    &FixOptions {
                        files: files.iter().collect(),
                        ignore_checks,
                        exclude: common.exclude.iter().collect(),
                        recursive: common.recursive,
                        quiet: cli.quiet,
                        no_backup,
                        dry_run,
                    },
                    &current_dir,
                    &settings,
                )?,
            };

            return Ok(if unfixed_warnings == 0 { 0 } else { 1 });
        }
        Command::Diff {
            files,
            exclude,
            verbose,
        } => {
            ensure_no_stdin("diff", &files).unwrap_or_else(|err| err.exit());

            if verbose && cli.quiet {
                usage_error("diff", "--quiet and --verbose cannot be used together").exit();
            }

            let mut excludes = config
                .as_ref()
                .map_or_else(Vec::new, |config| config.exclude().to_vec());
            excludes.extend(
                exclude
                    .iter()
                    .map(|path| ExcludeFile::exact(path, &current_dir)),
            );

            let total_warnings = crate::diff(
                &DiffOptions {
                    files: files.iter().collect(),
                    quiet: cli.quiet,
                    verbose,
                    exclude_files: &excludes,
                    exclude_keys: config.as_ref().map_or(&[], |config| config.exclude_keys()),
                },
                &current_dir,
            )?;

            if total_warnings == 0 {
                return Ok(0);
            }
        }
        Command::Init { force } => {
            return crate::init::run(&current_dir, force, cli.quiet);
        }
    }

    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_cli() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn usage_error_falls_back_to_root_for_unknown_command() {
        let err = usage_error("unknown", "boom");

        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn input_kind_from_stdin() {
        assert_eq!(
            input_kind("check", &[PathBuf::from("-")]).expect("stdin input kind"),
            Input::Stdin
        );
    }

    #[test]
    fn input_kind_from_files() {
        assert_eq!(
            input_kind("check", &[PathBuf::from(".env")]).expect("files input kind"),
            Input::Files
        );
    }

    #[test]
    fn input_kind_rejects_stdin_with_other_paths() {
        let err = input_kind("check", &[PathBuf::from("-"), PathBuf::from(".env")])
            .expect_err("stdin mixed with files must be rejected");

        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn input_kind_rejects_duplicated_stdin() {
        let err = input_kind("check", &[PathBuf::from("-"), PathBuf::from("-")])
            .expect_err("duplicated stdin must be rejected");

        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }
}
