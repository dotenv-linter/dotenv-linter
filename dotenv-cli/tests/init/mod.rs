use std::{fs, path::Path};

use crate::common::*;

const CONFIG_FILE: &str = "dotenv-linter.toml";

fn config_path(testdir: &TestDir) -> std::path::PathBuf {
    Path::new(testdir.as_str()).join(CONFIG_FILE)
}

#[test]
fn creates_config_in_current_directory() {
    let testdir = TestDir::new();

    let output = testdir.test_command_success_and_get_output(["init"]);

    assert!(output.contains(CONFIG_FILE), "{output}");

    let content = fs::read_to_string(config_path(&testdir)).expect("read generated config");
    assert!(content.contains("version = 1"), "{content}");
    assert!(content.contains("[checks]"), "{content}");
    assert!(content.contains("ignore = []"), "{content}");

    testdir.close();
}

#[test]
fn generated_config_is_loaded() {
    let testdir = TestDir::new();
    testdir.test_command_success_and_get_output(["init"]);
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let expected_output = check_output(&[(".env", &[])]);

    testdir.test_command_success_with_args(
        with_default_args(&["check", testfile.as_str()]),
        expected_output,
    );
}

#[test]
fn refuses_to_overwrite_existing_config() {
    let testdir = TestDir::new();
    let config = testdir.create_testfile(CONFIG_FILE, "version = 1\n# custom\n");

    let assert = testdir
        .test_command_with_stdin(["init"], "")
        .failure()
        .code(1);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);

    assert!(stderr.contains("already exists"), "{stderr}");
    assert!(stderr.contains("--force"), "{stderr}");
    assert_eq!(config.contents(), "version = 1\n# custom\n");

    testdir.close();
}

#[test]
fn force_overwrites_existing_config() {
    let testdir = TestDir::new();
    let config = testdir.create_testfile(CONFIG_FILE, "version = 2\n");

    let output = testdir.test_command_success_and_get_output(["init", "--force"]);

    assert!(output.contains(CONFIG_FILE), "{output}");
    let content = config.contents();
    assert!(content.contains("version = 1"), "{content}");
    assert!(!content.contains("version = 2"), "{content}");

    testdir.close();
}

#[test]
fn quiet_init_prints_nothing() {
    let testdir = TestDir::new();

    testdir.test_command_success_with_args(["init", "--quiet"], "");
}
