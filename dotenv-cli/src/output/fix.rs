use std::path::Path;

use colored::*;
use dotenv_analyzer::Warning;
use dotenv_core::LineEntry;
use dotenv_finder::FileEntry;

/// Prefix for the backup output
const BACKUP_PREFIX: &str = "Original file was backed up to: ";

#[derive(Clone, Copy)]
enum Sink {
    Stdout,
    Stderr,
}

impl Sink {
    fn print_line(self, args: std::fmt::Arguments<'_>) {
        match self {
            Sink::Stdout => println!("{args}"),
            Sink::Stderr => eprintln!("{args}"),
        }
    }

    fn print_newline(self) {
        self.print_line(format_args!(""));
    }
}

pub struct FixOutput {
    // Quiet program output mode
    is_quiet_mode: bool,
    // Total number of files to check
    files_count: usize,
    // Where to write diagnostics
    sink: Sink,
}

impl FixOutput {
    pub fn stdout(is_quiet_mode: bool) -> Self {
        Self::with_sink(is_quiet_mode, Sink::Stdout)
    }

    /// Writes diagnostics to STDERR so that STDOUT can be used for content.
    pub fn stderr(is_quiet_mode: bool) -> Self {
        Self::with_sink(is_quiet_mode, Sink::Stderr)
    }

    fn with_sink(is_quiet_mode: bool, sink: Sink) -> Self {
        Self {
            is_quiet_mode,
            files_count: 0,
            sink,
        }
    }

    pub(crate) fn files_count(self, files_count: usize) -> Self {
        Self {
            files_count,
            ..self
        }
    }

    /// Prints information about a file in process
    pub fn print_processing_info(&self, file: &FileEntry) {
        if !self.is_quiet_mode {
            self.sink.print_line(format_args!("Fixing {file}"));
        }
    }

    pub fn print_total(&self, total: usize, unfixed: usize) {
        if total == 0 {
            self.sink.print_line(format_args!("\nNo warnings found"));
        } else if unfixed == 0 {
            self.sink
                .print_line(format_args!("\nAll warnings are fixed. Total: {total}"));
        }
    }

    /// Prints the backup file's path
    pub fn print_backup(&self, backup_path: &Path) {
        self.sink
            .print_line(format_args!("{BACKUP_PREFIX}{backup_path:?}"));
        if !self.is_quiet_mode {
            self.sink.print_newline();
        }
    }

    /// Prints warnings without any additional information
    pub fn print_warnings(&self, file: &FileEntry, warnings: &[Warning], file_index: usize) {
        if self.is_quiet_mode {
            return;
        }

        warnings.iter().for_each(|w| {
            let warning = format!(
                "{} {}: {}",
                format!("{}", w.line_number()).italic(),
                w.check_name().to_string().red().bold(),
                w.message()
            );

            let file = format!("{file}:").italic();
            self.sink.print_line(format_args!("{file}{warning}"))
        });

        let is_last_file = file_index == self.files_count - 1;
        if !warnings.is_empty() && !is_last_file {
            self.sink.print_newline();
        }
    }

    /// Prints no files found message
    pub fn print_nothing_to_fix(&self) {
        if self.is_quiet_mode || self.files_count > 0 {
            return;
        }

        self.sink.print_line(format_args!("Nothing to fix"));
    }

    /// Prints not all warnings fixed message
    pub fn print_not_all_warnings_fixed(&self) {
        if self.is_quiet_mode {
            return;
        }

        self.sink.print_line(format_args!(
            "{}",
            "Could not fix all warnings".red().bold()
        ));
    }

    /// Prints dry run message
    pub fn print_dry_run(&self, lines: &[LineEntry]) {
        if self.is_quiet_mode {
            return;
        }

        self.sink.print_line(format_args!(
            "{}\n",
            "Dry run - not changing any files on disk.".yellow().bold()
        ));

        for line in lines {
            self.sink.print_line(format_args!("{}", line.raw_string));
        }
    }
}
