use std::{fs::create_dir_all, path::Path};

use snapbox::{Data, cmd::Command};

#[track_caller]
fn test_help(name: &str, args: &[&str]) {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join("home-ro");
    create_dir_all(&home).unwrap();

    let rustover_init = snapbox::cmd::cargo_bin!("rustover-init");
    Command::new(rustover_init)
        .env("RUSTOVER_TERM_COLOR", "always")
        // once installed rustover asserts the presence of ~/.rustover/settings.toml if
        // Config is instantiated.
        .env("HOME", &home)
        .args(args)
        .assert()
        .success()
        .stdout_eq(Data::read_from(
            Path::new(&format!(
                "tests/suite/cli_rustover_init_ui/{name}.stdout.term.svg"
            )),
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

#[track_caller]
#[cfg(not(target_os = "windows"))] // On windows, we don't use rustover-init.sh
fn test_sh_help(name: &str, args: &[&str]) {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join("home-ro");
    create_dir_all(&home).unwrap();

    let project_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let rustover_init_sh = project_root.join("rustover-init.sh");
    Command::new(rustover_init_sh)
        .env("RUSTOVER_TERM_COLOR", "always")
        // once installed rustover asserts the presence of ~/.rustover/settings.toml if
        // Config is instantiated.
        .env("HOME", &home)
        .args(args)
        .assert()
        .success()
        .stdout_eq(Data::read_from(
            Path::new(&format!(
                "tests/suite/cli_rustover_init_ui/{name}.stdout.term.svg"
            )),
            None,
        ))
        .stderr_eq("");
}

#[test]
fn rustover_init_help_flag() {
    test_help("rustover_init_help_flag", &["--help"]);
}

#[test]
fn rustover_init_unknown_arg() {
    test_error("rustover_init_unknown_arg", &["--random"]);
}

#[test]
#[cfg(not(target_os = "windows"))] // On windows, we don't use rustover-init.sh
fn rustover_init_sh_help_flag() {
    test_sh_help("rustover_init_sh_help_flag", &["--help"]);
}
