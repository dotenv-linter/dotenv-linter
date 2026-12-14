use crate::common::TestDir;

#[test]
fn files_with_same_environment_variables() {
    let test_dir = TestDir::new();
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc\nBAR=def");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc\nBAR=def");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        ["diff", testfile_one.as_str(), testfile_two.as_str()],
        expected_output,
    );
}

#[test]
fn files_with_same_environment_variables_in_quiet_mode() {
    let test_dir = TestDir::new();
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc\nBAR=def");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc\nBAR=def");
    let expected_output = "";

    test_dir.test_command_success_with_args(
        [
            "diff",
            "--quiet",
            testfile_one.as_str(),
            testfile_two.as_str(),
        ],
        expected_output,
    );
}

#[test]
fn files_with_different_environment_variables() {
    let test_dir = TestDir::new();
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc\nBAR=def");
    let expected_output = "Comparing .env1\nComparing .env2\n.env1 is missing keys: BAR\n";

    test_dir.test_command_fail_with_args(
        ["diff", testfile_one.as_str(), testfile_two.as_str()],
        expected_output,
    )
}

#[test]
fn files_with_different_environment_variables_in_quiet_mode() {
    let test_dir = TestDir::new();
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc\nBAR=def");
    let expected_output = ".env1 is missing keys: BAR\n";

    test_dir.test_command_fail_with_args(
        [
            "diff",
            "--quiet",
            testfile_one.as_str(),
            testfile_two.as_str(),
        ],
        expected_output,
    )
}

#[test]
fn excludes_keys_from_diff() {
    let test_dir = TestDir::new();
    test_dir.create_testfile(
        "dotenv-linter.toml",
        r#"version = 1

[[diff.exclude-keys]]
path = ".env1"
keys = ["BAR", "^MOCK_.*$"]
"#,
    );
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc\nBAR=def\nMOCK_API=1");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        ["diff", testfile_one.as_str(), testfile_two.as_str()],
        expected_output,
    );
}

#[test]
fn excludes_whole_file_from_diff() {
    let test_dir = TestDir::new();
    test_dir.create_testfile(
        "dotenv-linter.toml",
        "version = 1\n\n[diff]\nexclude = [\".env.local\"]\n",
    );
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let testfile_local = test_dir.create_testfile(".env.local", "FOO=abc\nBAR=def");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        [
            "diff",
            testfile_one.as_str(),
            testfile_two.as_str(),
            testfile_local.as_str(),
        ],
        expected_output,
    );
}

#[test]
fn key_patterns_match_the_whole_key() {
    let test_dir = TestDir::new();
    test_dir.create_testfile(
        "dotenv-linter.toml",
        "version = 1\n\n[[diff.exclude-keys]]\npath = \".env1\"\nkeys = [\"FOO\"]\n",
    );
    let testfile_one = test_dir.create_testfile(".env1", "MY_FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "");
    let expected_output = "Comparing .env1\nComparing .env2\n.env2 is missing keys: MY_FOO\n";

    test_dir.test_command_fail_with_args(
        ["diff", testfile_one.as_str(), testfile_two.as_str()],
        expected_output,
    );
}

#[test]
fn resolves_config_excludes_relative_to_the_config_file() {
    let test_dir = TestDir::new();
    std::fs::create_dir_all(format!("{}/config", test_dir.as_str())).expect("create config dir");
    let config = test_dir.create_testfile(
        "config/dotenv-linter.toml",
        "version = 1\n\n[diff]\nexclude = [\"../.env.local\"]\n",
    );
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let testfile_local = test_dir.create_testfile(".env.local", "FOO=abc\nBAR=def");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        [
            "diff",
            testfile_one.as_str(),
            testfile_two.as_str(),
            testfile_local.as_str(),
            "--config",
            config.as_str(),
        ],
        expected_output,
    );
}

#[test]
fn excludes_files_with_a_glob() {
    let test_dir = TestDir::new();
    test_dir.create_testfile(
        "dotenv-linter.toml",
        "version = 1\n\n[diff]\nexclude = [\"environments/**/.env\"]\n",
    );
    std::fs::create_dir_all(format!("{}/environments/prod", test_dir.as_str()))
        .expect("create nested dir");
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let testfile_nested = test_dir.create_testfile("environments/prod/.env", "FOO=abc\nBAR=def");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        [
            "diff",
            testfile_one.as_str(),
            testfile_two.as_str(),
            testfile_nested.as_str(),
        ],
        expected_output,
    );
}

#[test]
fn excludes_files_from_diff_with_the_exclude_option() {
    let test_dir = TestDir::new();
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let testfile_local = test_dir.create_testfile(".env.local", "FOO=abc\nBAR=def");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        [
            "diff",
            testfile_one.as_str(),
            testfile_two.as_str(),
            testfile_local.as_str(),
            "--exclude",
            testfile_local.as_str(),
        ],
        expected_output,
    );
}

#[test]
fn cli_exclude_does_not_support_glob_patterns() {
    let test_dir = TestDir::new();
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc\nBAR=def");
    let expected_output = "Comparing .env1\nComparing .env2\n.env1 is missing keys: BAR\n";

    test_dir.test_command_fail_with_args(
        [
            "diff",
            testfile_one.as_str(),
            testfile_two.as_str(),
            "--exclude",
            ".env*",
        ],
        expected_output,
    );
}

#[test]
fn merges_config_and_cli_excludes() {
    let test_dir = TestDir::new();
    test_dir.create_testfile(
        "dotenv-linter.toml",
        "version = 1\n\n[diff]\nexclude = [\".env.local\"]\n",
    );
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let testfile_local = test_dir.create_testfile(".env.local", "FOO=abc\nLOCAL_ONLY=1");
    let testfile_ci = test_dir.create_testfile(".env.ci", "FOO=abc\nCI_ONLY=1");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        [
            "diff",
            testfile_one.as_str(),
            testfile_two.as_str(),
            testfile_local.as_str(),
            testfile_ci.as_str(),
            "--exclude",
            testfile_ci.as_str(),
        ],
        expected_output,
    );
}

#[test]
fn verbose_mode_prints_ignored_keys() {
    let test_dir = TestDir::new();
    test_dir.create_testfile(
        "dotenv-linter.toml",
        "version = 1\n\n[[diff.exclude-keys]]\npath = \".env1\"\nkeys = [\"BAR\", \"^MOCK_.*$\"]\n",
    );
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc\nBAR=def\nMOCK_API=1");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let expected_output = "Comparing .env1\nIgnored 2 keys in .env1: BAR, MOCK_API\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        [
            "diff",
            "--verbose",
            testfile_one.as_str(),
            testfile_two.as_str(),
        ],
        expected_output,
    );
}

#[test]
fn verbose_mode_is_silent_without_ignored_keys() {
    let test_dir = TestDir::new();
    let testfile_one = test_dir.create_testfile(".env1", "FOO=abc");
    let testfile_two = test_dir.create_testfile(".env2", "FOO=abc");
    let expected_output = "Comparing .env1\nComparing .env2\nNo difference found\n";

    test_dir.test_command_success_with_args(
        [
            "diff",
            "--verbose",
            testfile_one.as_str(),
            testfile_two.as_str(),
        ],
        expected_output,
    );
}
