use std::{fs::create_dir_all, path::Path};

use rustover::test::{CliTestContext, Scenario};
use snapbox::{Data, cmd::Command};

#[track_caller]
fn test_help(name: &str, args: &[&str]) {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join("home-ro");
    create_dir_all(&home).unwrap();

    let rustover_init = snapbox::cmd::cargo_bin!("rustover-init");
    Command::new(rustover_init)
        .env("RUSTOVER_FORCE_ARG0", "rustover")
        .env("RUSTOVER_TERM_COLOR", "always")
        // once installed rustover asserts the presence of ~/.rustover/settings.toml if
        // Config is instantiated.
        .env("HOME", &home)
        .args(args)
        .assert()
        .success()
        .stdout_eq(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .stderr_eq("");
}

#[track_caller]
fn test_error(name: &str, args: &[&str]) {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join("home-ro");
    create_dir_all(&home).unwrap();

    let rustover_init = snapbox::cmd::cargo_bin!("rustover-init");
    Command::new(rustover_init)
        .env("RUSTOVER_FORCE_ARG0", "rustover")
        .env("RUSTOVER_TERM_COLOR", "always")
        // once installed rustover asserts the presence of ~/.rustover/settings.toml if
        // Config is instantiated.
        .env("HOME", &home)
        .args(args)
        .assert()
        .failure()
        .stdout_eq("")
        .stderr_eq(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stderr.term.svg")),
            None,
        ));
}

#[test]
fn rustover_help_cmd() {
    test_help("rustover_help_cmd", &["help"]);
}

#[test]
fn rustover_help_flag() {
    test_help("rustover_help_flag", &["--help"]);
}

#[test]
fn rustover_only_options() {
    test_error("rustover_only_options", &["-q"]);
}

#[tokio::test]
async fn rustover_check_updates_none() {
    let name = "rustover_check_updates_none";
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable", "beta", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustover", "check"], [("RUSTOVER_TERM_COLOR", "always")])
        .await
        .with_stdout(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .with_stderr("")
        .is_ok();
}

#[tokio::test]
async fn rustover_check_updates_some() {
    let name = "rustover_check_updates_some";
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustover", "toolchain", "install", "stable", "beta", "nightly"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect_with_env(["rustover", "check"], [("RUSTOVER_TERM_COLOR", "always")])
        .await
        .with_stdout(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .with_stderr("")
        .has_code(100);
}

#[test]
fn rustover_check_cmd_help_flag() {
    test_help("rustover_check_cmd_help_flag", &["check", "--help"]);
}

#[test]
fn rustover_completions_cmd_help_flag() {
    test_help(
        "rustover_completions_cmd_help_flag",
        &["completions", "--help"],
    );
}

#[test]
fn rustover_component_cmd_help_flag() {
    test_help("rustover_component_cmd_help_flag", &["component", "--help"]);
}

#[test]
fn rustover_component_cmd_add_cmd_help_flag() {
    test_help(
        "rustover_component_cmd_add_cmd_help_flag",
        &["component", "add", "--help"],
    );
}

#[tokio::test]
async fn rustover_component_list() {
    let name = "rustover_component_list";
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect_with_env(
            ["rustover", "component", "list"],
            [("RUSTOVER_TERM_COLOR", "always")],
        )
        .await
        .sort_stdout(true)
        .with_stdout(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .with_stderr("")
        .is_ok();
}

#[test]
fn rustover_component_cmd_list_cmd_help_flag() {
    test_help(
        "rustover_component_cmd_list_cmd_help_flag",
        &["component", "list", "--help"],
    );
}

#[test]
fn rustover_component_cmd_remove_cmd_help_flag() {
    test_help(
        "rustover_component_cmd_remove_cmd_help_flag",
        &["component", "remove", "--help"],
    );
}

#[test]
fn rustover_run_cmd_help_flag() {
    test_help("rustover_run_cmd_help_flag", &["run", "--help"]);
}

#[test]
fn rustover_self_cmd_help_flag() {
    test_help("rustover_self_cmd_help_flag", &["self", "--help"]);
}

#[test]
fn rustover_self_cmd_uninstall_cmd_help_flag() {
    test_help(
        "rustover_self_cmd_uninstall_cmd_help_flag",
        &["self", "uninstall", "--help"],
    );
}

#[test]
fn rustover_set_cmd_help_flag() {
    test_help("rustover_set_cmd_help_flag", &["set", "--help"]);
}

#[test]
fn rustover_set_cmd_auto_install_cmd_help_flag() {
    test_help(
        "rustover_set_cmd_auto_install_cmd_help_flag",
        &["set", "auto-install", "--help"],
    );
}

#[test]
fn rustover_set_cmd_default_host_cmd_help_flag() {
    test_help(
        "rustover_set_cmd_default_host_cmd_help_flag",
        &["set", "default-host", "--help"],
    );
}

#[test]
fn rustover_set_cmd_profile_cmd_help_flag() {
    test_help(
        "rustover_set_cmd_profile_cmd_help_flag",
        &["set", "profile", "--help"],
    );
}

#[tokio::test]
async fn rustover_show_toolchain() {
    let name = "rustover_show_toolchain";
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect_with_env(["rustover", "show"], [("RUSTOVER_TERM_COLOR", "always")])
        .await
        .extend_redactions([
            ("[RUSTOVER_DIR]", &cx.config.rustoverdir.to_string()),
            ("[CWD]", &cx.config.current_dir().display().to_string()),
        ])
        .with_stdout(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .with_stderr("")
        .is_ok();
}

#[test]
fn rustover_show_cmd_help_flag() {
    test_help("rustover_show_cmd_help_flag", &["show", "--help"]);
}

#[test]
fn rustover_show_cmd_active_toolchain_cmd_help_flag() {
    test_help(
        "rustover_show_cmd_active_toolchain_cmd_help_flag",
        &["show", "active-toolchain", "--help"],
    );
}

#[test]
fn rustover_show_cmd_home_cmd_help_flag() {
    test_help(
        "rustover_show_cmd_home_cmd_help_flag",
        &["show", "home", "--help"],
    );
}

#[test]
fn rustover_show_cmd_profile_cmd_help_flag() {
    test_help(
        "rustover_show_cmd_profile_cmd_help_flag",
        &["show", "profile", "--help"],
    );
}

#[test]
fn rustover_target_cmd_help_flag() {
    test_help("rustover_target_cmd_help_flag", &["target", "--help"]);
}

#[test]
fn rustover_target_cmd_add_cmd_help_flag() {
    test_help(
        "rustover_target_cmd_add_cmd_help_flag",
        &["target", "add", "--help"],
    );
}

#[test]
fn rustover_target_cmd_list_cmd_help_flag() {
    test_help(
        "rustover_target_cmd_list_cmd_help_flag",
        &["target", "list", "--help"],
    );
}

#[test]
fn rustover_target_cmd_remove_cmd_help_flag() {
    test_help(
        "rustover_target_cmd_remove_cmd_help_flag",
        &["target", "remove", "--help"],
    );
}

#[test]
fn rustover_toolchain_cmd_help_flag() {
    test_help("rustover_toolchain_cmd_help_flag", &["toolchain", "--help"]);
}

#[test]
fn rustover_toolchain_cmd_install_cmd_help_flag() {
    test_help(
        "rustover_toolchain_cmd_install_cmd_help_flag",
        &["toolchain", "install", "--help"],
    );
}

#[test]
fn rustover_toolchain_cmd_link_cmd_help_flag() {
    test_help(
        "rustover_toolchain_cmd_link_cmd_help_flag",
        &["toolchain", "link", "--help"],
    );
}

#[tokio::test]
async fn rustover_toolchain_list() {
    let name = "rustover_toolchain_list";
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "update", "beta-2015-01-01"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(
            ["rustover", "toolchain", "list"],
            [("RUSTOVER_TERM_COLOR", "always")],
        )
        .await
        .with_stdout(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .with_stderr("")
        .is_ok();
}

#[test]
fn rustover_toolchain_cmd_list_cmd_help_flag() {
    test_help(
        "rustover_toolchain_cmd_list_cmd_help_flag",
        &["toolchain", "list", "--help"],
    );
}

#[test]
fn rustover_toolchain_cmd_uninstall_cmd_help_flag() {
    test_help(
        "rustover_toolchain_cmd_uninstall_cmd_help_flag",
        &["toolchain", "uninstall", "--help"],
    );
}

#[test]
fn rustover_toolchain_cmd_pin_cmd_help_flag() {
    test_help(
        "rustover_toolchain_cmd_pin_cmd_help_flag",
        &["toolchain", "pin", "--help"],
    );
}

#[tokio::test]
async fn rustover_update_no_change() {
    let name = "rustover_update_no_change";
    let cx = CliTestContext::new(Scenario::ArchivesV2_2015_01_01).await;
    cx.config
        .expect(["rustover", "update", "stable"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustover", "update"], [("RUSTOVER_TERM_COLOR", "always")])
        .await
        .with_stdout(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .with_stderr(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stderr.term.svg")),
            None,
        ))
        .is_ok();
}

#[tokio::test]
async fn rustover_update_updated() {
    let name = "rustover_update_updated";
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustover", "toolchain", "install", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect_with_env(["rustover", "update"], [("RUSTOVER_TERM_COLOR", "always")])
        .await
        .with_stdout(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stdout.term.svg")),
            None,
        ))
        .with_stderr(Data::read_from(
            Path::new(&format!("tests/suite/cli_rustover_ui/{name}.stderr.term.svg")),
            None,
        ))
        .is_ok();
}

#[test]
fn rustover_update_cmd_help_flag() {
    test_help("rustover_update_cmd_help_flag", &["update", "--help"]);
}

#[test]
fn rustover_which_cmd_help_flag() {
    test_help("rustover_which_cmd_help_flag", &["which", "--help"]);
}

#[test]
fn rustover_unknown_arg() {
    test_error("rustover_unknown_arg", &["random"]);
}
