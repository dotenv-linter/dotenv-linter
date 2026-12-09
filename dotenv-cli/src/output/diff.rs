use std::{collections::BTreeSet, path::Path};

use colored::Colorize;
use dotenv_finder::FileEntry;

use crate::diff::DiffWarning;

pub struct DiffOutput {
    // Quiet program output mode
    is_quiet_mode: bool,
    // Verbose program output mode
    is_verbose: bool,
}

impl DiffOutput {
    pub fn new(is_quiet_mode: bool, is_verbose: bool) -> Self {
        DiffOutput {
            is_quiet_mode,
            is_verbose,
        }
    }

    /// Prints information about a file in process
    pub fn print_processing_info(&self, file: &FileEntry) {
        if !self.is_quiet_mode {
            println!("Comparing {file}");
        }
    }

    /// Prints keys ignored in a file, but only in verbose mode
    pub fn print_ignored_keys(&self, path: &Path, keys: &BTreeSet<String>) {
        if self.is_quiet_mode || !self.is_verbose || keys.is_empty() {
            return;
        }

        let noun = if keys.len() == 1 { "key" } else { "keys" };

        println!(
            "Ignored {} {} in {}: {}",
            keys.len(),
            noun,
            path.display().to_string().italic(),
            keys.iter()
                .map(|key| key.yellow().to_string())
                .collect::<Vec<String>>()
                .join(", ")
        );
    }

    /// Prints warnings without any additional information
    pub fn print_warnings(&self, warnings: &[DiffWarning]) {
        warnings.iter().for_each(|w| {
            println!(
                "{} is missing keys: {}",
                w.path().display().to_string().italic(),
                w.missing_keys()
                    .iter()
                    .map(|k| k.red().bold().to_string())
                    .collect::<Vec<String>>()
                    .join(", ")
            )
        })
    }

    /// Prints 'Nothing to compare' in the absence of '.env' files for compare
    pub fn print_nothing_to_compare(&self) {
        if !self.is_quiet_mode {
            println!("Nothing to compare");
        }
    }

    /// Prints "No difference found" when the two compared files have no difference
    pub fn print_no_difference_found(&self) {
        if !self.is_quiet_mode {
            println!("No difference found");
        }
    }
}
