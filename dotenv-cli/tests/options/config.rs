use std::collections::HashMap;

use crate::common::*;

const VALID_CONFIG: &str = "version = 1\n";
const EXTRA_CHARS_CONFIG: &str =
    "version = 1\n\n[checks.incorrect-delimiter]\nextra-chars = [\".\"]\n";
const IGNORE_CHECKS_CONFIG: &str = "version = 1\n\n[checks]\nignore = [\"LowercaseKey\"]\n";

#[test]
fn accepts_valid_config() {
    let testdir = TestDir::new();
    testdir.create_testfile("dotenv-linter.toml", VALID_CONFIG);
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = &["check", testfile.as_str()];

    let expected_output = check_output(&[(".env", &[])]);

    testdir.test_command_success_with_args(with_default_args(args), expected_output);
}

#[test]
fn rejects_unsupported_version() {
    let testdir = TestDir::new();
    testdir.create_testfile("dotenv-linter.toml", "version = 2\n");
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = ["check", testfile.as_str()];
    let args = with_default_args(&args);

    let assert = testdir.test_command_with_stdin(args, "").failure().code(1);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);

    assert!(stderr.contains("unsupported config version 2"), "{stderr}");
}

#[test]
fn ignores_config_from_parent_directory() {
    let parent = TestDir::new();
    parent.create_testfile("dotenv-linter.toml", "version = 2\n");
    let testdir = parent.subdir();
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = &["check", testfile.as_str()];

    let expected_output = check_output(&[(".env", &[])]);

    testdir.test_command_success_with_args(with_default_args(args), expected_output);
}

#[test]
fn uses_explicit_config() {
    let config_dir = TestDir::new();
    let config = config_dir.create_testfile("custom.toml", "version = 2\n");
    let testdir = TestDir::new();
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = ["check", testfile.as_str(), "--config", config.as_str()];
    let args = with_default_args(&args);

    let assert = testdir.test_command_with_stdin(args, "").failure().code(1);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);

    assert!(stderr.contains("unsupported config version 2"), "{stderr}");
    config_dir.close();
}

#[test]
fn uses_config_from_env() {
    let config_dir = TestDir::new();
    let config = config_dir.create_testfile("custom.toml", "version = 2\n");
    let mut envs = HashMap::new();
    envs.insert(
        "DOTENV_LINTER_CONFIG".to_string(),
        config.as_str().to_string(),
    );
    let testdir = TestDir::with_envs(envs);
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = ["check", testfile.as_str()];
    let args = with_default_args(&args);

    let assert = testdir.test_command_with_stdin(args, "").failure().code(1);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);

    assert!(stderr.contains("unsupported config version 2"), "{stderr}");
    config_dir.close();
    testdir.close();
}

#[test]
fn cli_config_overrides_env() {
    let env_config_dir = TestDir::new();
    let env_config = env_config_dir.create_testfile("bad.toml", "version = 2\n");
    let mut envs = HashMap::new();
    envs.insert(
        "DOTENV_LINTER_CONFIG".to_string(),
        env_config.as_str().to_string(),
    );
    let testdir = TestDir::with_envs(envs);
    let config = testdir.create_testfile("good.toml", VALID_CONFIG);
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = ["check", testfile.as_str(), "--config", config.as_str()];
    let expected_output = check_output(&[(".env", &[])]);

    testdir.test_command_success_with_args(with_default_args(&args), expected_output);
    env_config_dir.close();
}

#[test]
fn rejects_missing_config_from_env() {
    let config_dir = TestDir::new();
    let missing = format!("{}/missing.toml", config_dir.as_str());
    let mut envs = HashMap::new();
    envs.insert("DOTENV_LINTER_CONFIG".to_string(), missing);
    let testdir = TestDir::with_envs(envs);
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = ["check", testfile.as_str()];
    let args = with_default_args(&args);

    let assert = testdir.test_command_with_stdin(args, "").failure().code(1);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);

    assert!(stderr.contains("failed to read"), "{stderr}");
    config_dir.close();
    testdir.close();
}

#[test]
fn rejects_missing_explicit_config() {
    let testdir = TestDir::new();
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let missing = format!("{}/missing.toml", testdir.as_str());
    let args = ["check", testfile.as_str(), "--config", missing.as_str()];
    let args = with_default_args(&args);

    let assert = testdir.test_command_with_stdin(args, "").failure().code(1);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);

    assert!(stderr.contains("failed to read"), "{stderr}");
}

#[test]
fn allows_extra_delimiter_chars() {
    let testdir = TestDir::new();
    testdir.create_testfile("dotenv-linter.toml", EXTRA_CHARS_CONFIG);
    let testfile = testdir.create_testfile(
        ".env",
        "LOGGING__CONSOLE__LOGLEVEL__MICROSOFT.HOSTING.LIFETIME=Warning\n",
    );
    let args = &["check", testfile.as_str()];

    let expected_output = check_output(&[(".env", &[])]);

    testdir.test_command_success_with_args(with_default_args(args), expected_output);
}

#[test]
fn ignores_checks_from_config() {
    let testdir = TestDir::new();
    testdir.create_testfile("dotenv-linter.toml", IGNORE_CHECKS_CONFIG);
    let testfile = testdir.create_testfile(".env", "foo=BAR\n");
    let args = &["check", testfile.as_str()];

    let expected_output = check_output(&[(".env", &[])]);

    testdir.test_command_success_with_args(with_default_args(args), expected_output);
}

#[test]
fn combines_config_and_cli_ignore_checks() {
    let testdir = TestDir::new();
    testdir.create_testfile("dotenv-linter.toml", IGNORE_CHECKS_CONFIG);
    let testfile = testdir.create_testfile(".env", "FOO=BAR\nBAR=BAZ\n");
    let args = &[
        "check",
        testfile.as_str(),
        "--ignore-checks",
        "UnorderedKey",
    ];

    let expected_output = check_output(&[(".env", &[])]);

    testdir.test_command_success_with_args(with_default_args(args), expected_output);
}

#[test]
fn config_ignore_checks_applies_to_fix() {
    let testdir = TestDir::new();
    testdir.create_testfile("dotenv-linter.toml", IGNORE_CHECKS_CONFIG);
    let testfile = testdir.create_testfile(".env", "foo=BAR\n");

    let expected_output = fix_output(&[(".env", &[])]);

    testdir.test_command_fix_success(expected_output);

    assert_eq!(testfile.contents().as_str(), "foo=BAR\n");

    testdir.close();
}

#[test]
fn rejects_invalid_exclude_pattern() {
    let testdir = TestDir::new();
    testdir.create_testfile(
        "dotenv-linter.toml",
        "version = 1\n\n[diff]\nexclude = [\"[\"]\n",
    );
    let testfile = testdir.create_testfile(".env", "FOO=BAR\n");
    let args = ["check", testfile.as_str()];
    let args = with_default_args(&args);

    let assert = testdir.test_command_with_stdin(args, "").failure().code(1);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr);

    assert!(stderr.contains("invalid path pattern"), "{stderr}");
}

#[test]
fn keeps_extra_delimiter_chars_while_fixing() {
    let testdir = TestDir::new();
    testdir.create_testfile("dotenv-linter.toml", EXTRA_CHARS_CONFIG);
    let testfile = testdir.create_testfile(
        ".env",
        "LOGGING__CONSOLE__LOGLEVEL__MICROSOFT.HOSTING-LIFETIME=Warning\n",
    );
    let expected_output = fix_output(&[(
        ".env",
        &[
            ".env:1 IncorrectDelimiter: The LOGGING__CONSOLE__LOGLEVEL__MICROSOFT.HOSTING-LIFETIME key has incorrect delimiter",
        ],
    )]);

    testdir.test_command_fix_success(expected_output);

    assert_eq!(
        testfile.contents().as_str(),
        "LOGGING__CONSOLE__LOGLEVEL__MICROSOFT.HOSTING_LIFETIME=Warning\n"
    );

    testdir.close();
}
