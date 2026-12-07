#[cfg(not(windows))]
use std::fs::canonicalize;
use std::{borrow::Cow, collections::HashMap, ffi::OsStr, str::from_utf8};

use assert_cmd::Command;
#[cfg(windows)]
use dunce::canonicalize;
use tempfile::{TempDir, tempdir, tempdir_in};

use crate::common::{test_file::TestFile, test_link::create_test_symlink};

/// Windows only grants `SeCreateSymbolicLinkPrivilege` to administrators, or to
/// any user when Developer Mode is enabled. Without it `symlink_dir` fails with
/// `ERROR_PRIVILEGE_NOT_HELD`.
#[cfg(windows)]
const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;

/// Use to test commands in temporary directories
pub struct TestDir {
    current_dir: TempDir,
    envs: HashMap<String, String>,
}

impl TestDir {
    /// Generate a new TestDir
    pub fn new() -> Self {
        Self {
            current_dir: tempdir().expect("create testdir"),
            envs: Default::default(),
        }
    }

    // Only used in tests
    #[allow(dead_code)]
    pub fn with_envs(envs: HashMap<String, String>) -> Self {
        Self {
            current_dir: tempdir().expect("create testdir with envs"),
            envs,
        }
    }

    /// Create a new TestDir within an existing one
    pub fn subdir(&self) -> Self {
        Self {
            current_dir: tempdir_in(&self.current_dir).expect("create subdir"),
            envs: self.envs.clone(),
        }
    }

    /// Explicitly panic if unable to remove TestDir from filesystem
    pub fn close(self) {
        self.current_dir.close().expect("remove testdir");
    }

    /// Get relative path between TestDir and a subdirectory TestDir
    pub fn relative_path<'a>(&self, subdir: &'a Self) -> Cow<'a, str> {
        subdir
            .current_dir
            .path()
            .strip_prefix(self.current_dir.path())
            .expect("strip dir from subdir path")
            .to_string_lossy()
    }

    /// Create a TestFile within the TestDir
    pub fn create_testfile(&self, name: &str, contents: &str) -> TestFile {
        TestFile::new(&self.current_dir, name, contents)
    }

    /// Create a new TestLink to a TestDir within the TestDir.
    ///
    /// Returns `false` when the platform refuses to create a symlink for an
    /// unprivileged user, which is the default on Windows.
    pub fn create_symlink(&self, source_test_dir: &Self, name: &str) -> bool {
        let dest = &self.current_dir.path().join(name);
        match create_test_symlink(&source_test_dir.current_dir, dest) {
            Ok(()) => true,
            #[cfg(windows)]
            Err(err) if err.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) => false,
            Err(err) => panic!("create symlink: {err}"),
        }
    }

    /// Get full path of TestDir as a &str
    pub fn as_str(&self) -> &str {
        self.current_dir
            .path()
            .to_str()
            .expect("convert directory to &str")
    }

    /// Run the default CLI binary, with command line arguments,
    /// in this TestDir and check it succeeds.
    ///
    /// This method removes the TestDir when command has finished.
    pub fn test_command_success_with_args<I, S, T>(self, args: I, expected_output: T)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
        T: Into<String>,
    {
        let expected_output = expected_output.into();
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(args)
            .assert()
            .success()
            .stdout(expected_output);

        self.close();
    }

    /// Run the default CLI binary, with command line arguments,
    /// in this TestDir and check it fails.
    ///
    /// This method removes the TestDir when command has finished.
    pub fn test_command_fail_with_args<I, S, T>(self, args: I, expected_output: T)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
        T: Into<String>,
    {
        let expected_output = expected_output.into();
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(args)
            .assert()
            .failure()
            .code(1)
            .stdout(expected_output);

        self.close();
    }

    /// Run the default CLI binary, with "-f", in this TestDir and check it succeeds.
    ///
    /// This method does NOT remove TestDir when finished
    pub fn test_command_fix_success<T>(&self, expected_output: T)
    where
        T: Into<String>,
    {
        let expected_output = expected_output.into();
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(["fix", "--no-backup", "."])
            .assert()
            .success()
            .stdout(expected_output);
    }

    /// Run the default CLI binary, with "-f", in this TestDir and check it
    /// fails because some warnings could not be fixed.
    ///
    /// This method does NOT remove TestDir when finished
    pub fn test_command_fix_fail<T>(&self, expected_output: T)
    where
        T: Into<String>,
    {
        let expected_output = expected_output.into();
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(["fix", "--no-backup", "."])
            .assert()
            .failure()
            .code(1)
            .stdout(expected_output);
    }

    /// Run the default CLI binary, with "-f", in this TestDir and check it succeeds.
    ///
    /// This method does NOT remove TestDir when finished
    pub fn test_command_fix_success_without_output(&self) {
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(["fix", "--no-backup", "."])
            .assert()
            .success();
    }

    /// Run the default CLI binary, with "-f" and other provided arguments,
    /// in this TestDir and check it succeeds.
    ///
    /// This method does NOT remove TestDir when finished
    pub fn test_command_fix_success_with_args<I, S, T>(&self, expected_output: T, ext_args: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
        T: Into<String>,
    {
        let expected_output = expected_output.into();
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(["fix", "--no-backup", "."])
            .args(ext_args)
            .assert()
            .success()
            .stdout(expected_output);
    }

    /// Run the default CLI binary, with command line arguments,
    /// in this TestDir and check it succeeds.
    ///
    /// This method does NOT remove TestDir when finished
    pub fn test_command_success_with_args_without_closing<I, S>(&self, args: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(args)
            .assert()
            .success();
    }

    /// Run the default CLI binary, with command line arguments, in this TestDir
    /// and check it succeeds. Return the output from the command.
    ///
    /// This method does NOT remove TestDir when finished
    pub fn test_command_success_and_get_output<I, S>(&self, args: I) -> String
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        String::from(
            from_utf8(
                cmd.current_dir(&canonical_current_dir)
                    .args(args)
                    .assert()
                    .success()
                    .get_output()
                    .stdout
                    .as_slice(),
            )
            .expect("convert to &str"),
        )
    }

    /// Run the default CLI binary with command line arguments and STDIN content.
    ///
    /// This method does NOT remove TestDir when finished.
    pub fn test_command_with_stdin<I, S>(&self, args: I, stdin: &str) -> assert_cmd::assert::Assert
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.test_command_with_stdin_bytes(args, stdin.as_bytes())
    }

    /// Run the default CLI binary with command line arguments and raw STDIN bytes.
    ///
    /// This method does NOT remove TestDir when finished.
    pub fn test_command_with_stdin_bytes<I, S>(
        &self,
        args: I,
        stdin: &[u8],
    ) -> assert_cmd::assert::Assert
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.init_cmd();
        let canonical_current_dir = canonicalize(&self.current_dir).expect("canonical current dir");
        cmd.current_dir(&canonical_current_dir)
            .args(args)
            .write_stdin(stdin.to_vec())
            .assert()
    }

    fn init_cmd(&self) -> Command {
        let mut cmd = Command::cargo_bin(env!("CARGO_PKG_NAME")).expect("command from binary name");

        cmd.envs(&self.envs);

        cmd
    }
}
