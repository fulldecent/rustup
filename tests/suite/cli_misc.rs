//! Test cases of the rustover command that do not depend on the
//! dist server, mostly derived from multirust/test-v2.sh

use std::{
    env::{self, consts::EXE_SUFFIX},
    fs,
    path::Path,
    str,
};

use itertools::Itertools;
use rustover::{
    test::{Assert, CliTestContext, MULTI_ARCH1, Scenario, this_host_tuple},
    utils,
    utils::raw::symlink_dir,
};

#[tokio::test]
async fn smoke_test() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config.expect(["rustover", "--version"]).await.is_ok();
}

#[tokio::test]
async fn version_mentions_rustc_version_confusion() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustover", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: this is the version for the rustover toolchain manager, not the rustc compiler
...
"#]])
        .is_ok();

    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    cx.config
        .expect(["rustover", "+nightly", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: the currently active `rustc` version is `1.3.0 (hash-nightly-2)`
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn no_colors_in_piped_error_output() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustc"])
        .await
        .is_err()
        .without_stderr("\u{1b}");
}

#[tokio::test]
async fn rustc_ignores_rustover_toolchain_env_var() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect_with_env(["rustc"], [("RUSTOVER_TOOLCHAIN", "bogus")])
        .await
        .with_stderr(snapbox::str![[r#"
error: rustover could not choose a version of rustc to run, because one wasn't specified explicitly, and no rust-toolchain.toml was found.
help: pass a +toolchain argument, or add a rust-toolchain.toml file.

"#]])
        .is_err();
}

#[tokio::test]
async fn custom_invalid_names() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "link", "nightly", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'nightly'
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "toolchain", "link", "beta", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'beta'
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "toolchain", "link", "stable", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'stable'
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "toolchain", "link", "bad name", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'bad name'
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "toolchain", "link", "foo#bar", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'foo#bar'
...
"#]])
        .is_err();
}

#[tokio::test]
async fn custom_invalid_names_with_archive_dates() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "link", "nightly-2015-01-01", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'nightly-2015-01-01'
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "toolchain", "link", "beta-2015-01-01", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'beta-2015-01-01'
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "toolchain", "link", "stable-2015-01-01", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid custom toolchain name 'stable-2015-01-01'
...
"#]])
        .is_err();
}

// Regression test for newline placement
#[tokio::test]
async fn update_all_no_update_whitespace() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] installed - 1.3.0 (hash-nightly-2)


"#]]);
}

// Issue #145
#[tokio::test]
async fn update_works_without_term() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let mut cmd = cx.config.cmd("rustover", ["update", "nightly"]);
    cx.config.env(&mut cmd);
    cmd.env_remove("TERM");

    let out = cmd.output().unwrap();
    assert!(out.status.success());
}

// Issue #1738
#[tokio::test]
async fn show_works_with_dumb_term() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config.pin("stable");
    let mut cmd = cx.config.cmd("rustover", ["show"]);
    cx.config.env(&mut cmd);
    cmd.env("TERM", "dumb");
    assert!(cmd.spawn().unwrap().wait().unwrap().success());
}

// Issue #2425
// Exit with error and help output when called without subcommand.
#[tokio::test]
async fn subcommand_required_for_target() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let mut cmd = cx.config.cmd("rustover", ["target"]);
    cx.config.env(&mut cmd);
    let out = cmd.output().unwrap();
    assert!(!out.status.success());
    assert_eq!(out.status.code().unwrap(), 1);
    assert!(str::from_utf8(&out.stdout).unwrap().contains("Usage"));
}

// Issue #2425
// Exit with error and help output when called without subcommand.
#[tokio::test]
async fn subcommand_required_for_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let mut cmd = cx.config.cmd("rustover", ["toolchain"]);
    cx.config.env(&mut cmd);
    let out = cmd.output().unwrap();
    assert!(!out.status.success());
    assert_eq!(out.status.code().unwrap(), 1);
    assert!(str::from_utf8(&out.stdout).unwrap().contains("Usage"));
}


// Issue #2425
// Exit with error and help output when called without subcommand.
#[tokio::test]
async fn subcommand_required_for_self() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let mut cmd = cx.config.cmd("rustover", ["self"]);
    cx.config.env(&mut cmd);
    let out = cmd.output().unwrap();
    assert!(!out.status.success());
    assert_eq!(out.status.code().unwrap(), 1);
    assert!(str::from_utf8(&out.stdout).unwrap().contains("Usage"));
}

#[tokio::test]
async fn multi_host_smoke_test() {
    // We cannot run this test if the current host tuple is equal to the
    // multi-arch tuple, but this should never be the case.  Check that just
    // to be sure.
    assert_ne!(this_host_tuple(), MULTI_ARCH1);

    let cx = CliTestContext::new(Scenario::MultiHost).await;
    let toolchain = format!("nightly-{MULTI_ARCH1}");
    cx.config
        .expect([
            "rustover",
            "toolchain",
            "install",
            &toolchain,
            "--force-non-host",
        ])
        .await
        .is_ok();
    cx.config.pin(&toolchain);
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (xxxx-nightly-2)

"#]])
        .is_ok(); // cross-host mocks have their own versions
}

#[tokio::test]
async fn custom_toolchain_cargo_fallback_proxy() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = cx.config.customdir.join("custom-1");

    cx.config
        .expect([
            "rustover",
            "toolchain",
            "link",
            "mytoolchain",
            &path.to_string_lossy(),
        ])
        .await
        .is_ok();
    cx.config.pin("mytoolchain");

    cx.config
        .expect(["rustover", "update", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();

    cx.config.expect(["rustover", "update", "beta"]).await.is_ok();
    cx.config
        .expect(["cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();

    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn custom_toolchain_cargo_fallback_run() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = cx.config.customdir.join("custom-1");

    cx.config
        .expect([
            "rustover",
            "toolchain",
            "link",
            "mytoolchain",
            &path.to_string_lossy(),
        ])
        .await
        .is_ok();
    cx.config.pin("mytoolchain");

    cx.config
        .expect(["rustover", "update", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+mytoolchain", "run", "cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();

    cx.config.expect(["rustover", "update", "beta"]).await.is_ok();
    cx.config
        .expect(["rustover", "+mytoolchain", "run", "cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();

    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+mytoolchain", "run", "cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn rustover_run_searches_path() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    #[cfg(windows)]
    let hello_cmd = &["rustover", "+nightly", "run", "cmd", "/C", "echo hello"];
    #[cfg(not(windows))]
    let hello_cmd = &["rustover", "+nightly", "run", "sh", "-c", "echo hello"];

    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(hello_cmd)
        .await
        .with_stdout(snapbox::str![[r#"
hello

"#]])
        .is_ok();
}

#[tokio::test]
async fn rustover_prepends_toolchain_bin() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    let assert_ok_with_paths = |assert: &Assert, data| {
        assert.is_ok();
        let stderr = env::split_paths(&assert.output.stderr)
            .format_with("\n", |p, f| f(&p.display()))
            .to_string();
        let stderr = assert.redact(&stderr);
        snapbox::assert_data_eq!(stderr, data);
    };

    let toolchain_bin = cx
        .config
        .rustoverdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()))
        .join("bin");
    assert_ok_with_paths(
        cx.config
            .expect(["cargo", "--echo-env", "PATH"])
            .await
            .extend_redactions([("[TOOLCHAIN_BIN]", &toolchain_bin)]),
        snapbox::str![[r#"
[TOOLCHAIN_BIN]
...
"#]],
    );

    assert_ok_with_paths(
        cx.config
            .expect_with_env(["cargo", "--echo-env", "PATH"], [("PATH", "")])
            .await
            .extend_redactions([("[TOOLCHAIN_BIN]", &toolchain_bin)]),
        snapbox::str![[r#"
[TOOLCHAIN_BIN]
...
"#]],
    );

    assert_ok_with_paths(
        cx.config
            .expect_with_env(
                ["cargo", "--echo-env", "PATH"],
                [("PATH", &*cx.config.exedir.display().to_string())],
            )
            .await
            .extend_redactions([
                ("[TOOLCHAIN_BIN]", &toolchain_bin),
                ("[EXEDIR]", &cx.config.exedir),
            ]),
        snapbox::str![[r#"
[TOOLCHAIN_BIN]
[EXEDIR]
...
"#]],
    );
}

#[tokio::test]
async fn rustover_failed_path_search() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    use std::env::consts::EXE_SUFFIX;

    let rustover_path = cx.config.exedir.join(format!("rustover{EXE_SUFFIX}"));
    let tool_path = cx.config.exedir.join(format!("fake_proxy{EXE_SUFFIX}"));
    utils::hardlink_file(&rustover_path, &tool_path).expect("Failed to create fake proxy for test");

    cx.config
        .expect([
            "rustover",
            "toolchain",
            "link",
            "custom",
            &cx.config.customdir.join("custom-1").to_string_lossy(),
        ])
        .await
        .is_ok();

    cx.config.pin("custom");

    let broken = &["rustover", "+custom", "run", "fake_proxy"];
    cx.config
        .expect(broken)
        .await
        .with_stderr(snapbox::str![[r#"
...
error: unknown proxy name: 'fake_proxy'; valid proxy names are 'rustc', 'rustdoc', 'cargo', 'rust-lldb', 'rust-gdb', 'rust-gdbgui', 'rls', 'cargo-clippy', 'clippy-driver', 'cargo-miri', 'rust-analyzer', 'rustfmt', 'cargo-fmt'
...
"#]])
        .is_err();

    // Hardlink will be automatically cleaned up by test setup code
}

#[tokio::test]
async fn rustover_failed_path_search_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    use std::env::consts::EXE_SUFFIX;

    let rustover_path = cx.config.exedir.join(format!("rustover{EXE_SUFFIX}"));
    let tool_path = cx.config.exedir.join(format!("cargo-miri{EXE_SUFFIX}"));
    utils::hardlink_file(&rustover_path, &tool_path)
        .expect("Failed to create fake cargo-miri for test");

    cx.config
        .expect([
            "rustover",
            "toolchain",
            "link",
            "custom-1",
            &cx.config.customdir.join("custom-1").to_string_lossy(),
        ])
        .await
        .is_ok();

    cx.config
        .expect([
            "rustover",
            "toolchain",
            "link",
            "custom-2",
            &cx.config.customdir.join("custom-2").to_string_lossy(),
        ])
        .await
        .is_ok();

    cx.config.pin("custom-2");

    let broken = &["rustover", "+custom-1", "run", "cargo-miri"];
    cx.config
        .expect(broken)
        .await
        .with_stderr(snapbox::str![[r#"
...
note: this is a custom toolchain, which cannot use `rustover component add`
help: if you built this toolchain from source, and used `rustover toolchain link`, then you may be able to build the component with `x.py`
...
"#]])
        .is_err();

    let broken = &["rustover", "+custom-2", "run", "cargo-miri"];
    cx.config
        .expect(broken)
        .await
        .with_stderr(snapbox::str![[r#"
...
note: this is a custom toolchain, which cannot use `rustover component add`
help: if you built this toolchain from source, and used `rustover toolchain link`, then you may be able to build the component with `x.py`
...
"#]])
        .is_err();

    // Hardlink will be automatically cleaned up by test setup code
}

#[tokio::test]
async fn rustover_run_installs_when_missing() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+nightly", "run", "rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn rustover_run_install() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+nightly", "run", "cargo", "--version"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+nightly", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn toolchains_are_resolved_early() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    let full_toolchain = format!("nightly-{}", this_host_tuple());
    cx.config
        .expect(["rustover", "toolchain", "install", &full_toolchain])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: syncing channel updates for nightly-[HOST_TUPLE]
...
"#]])
        .is_ok();
}

// #190
#[tokio::test]
async fn proxies_pass_empty_args() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustover", "+nightly", "run", "rustc", "--empty-arg-test", ""])
        .await
        .is_ok();
}

#[tokio::test]
async fn rls_exists_in_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config.pin("stable");
    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();

    assert!(cx.config.exedir.join(format!("rls{EXE_SUFFIX}")).exists());
    cx.config.expect(["rls", "--version"]).await.is_ok();
}

#[tokio::test]
async fn run_rls_when_not_available_in_toolchain() {
    let cx = CliTestContext::new(Scenario::UnavailableRls).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rls", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: the 'rls' component which provides the command 'rls[EXE]' is not available for the 'nightly-[HOST_TUPLE]' toolchain

"#]])
        .is_err();

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();
    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();

    cx.config.expect(["rls", "--version"]).await.is_ok();
}

#[tokio::test]
async fn run_rls_when_not_installed() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config.pin("stable");
    cx.config
        .expect(["rls", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: 'rls[EXE]' is not installed for the toolchain 'stable-[HOST_TUPLE]'.
help: run `rustover +stable-[HOST_TUPLE] component add rls` to install it

"#]])
        .is_err();
}

#[tokio::test]
async fn run_rls_when_not_installed_for_nightly() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config.pin("stable");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rls", "+nightly", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: 'rls[EXE]' is not installed for the toolchain 'nightly-[HOST_TUPLE]'.
help: run `rustover +nightly-[HOST_TUPLE] component add rls` to install it

"#]])
        .is_err();
}

#[tokio::test]
async fn run_rust_lldb_when_not_in_toolchain() {
    let cx = CliTestContext::new(Scenario::UnavailableRls).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rust-lldb", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: the 'rust-lldb[EXE]' binary, normally provided by the 'rustc' component, is not applicable to the 'nightly-[HOST_TUPLE]' toolchain

"#]])
        .is_err();
}

#[tokio::test]
async fn rename_rls_before() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();

    assert!(cx.config.exedir.join(format!("rls{EXE_SUFFIX}")).exists());
    cx.config.expect(["rls", "--version"]).await.is_ok();
}

#[tokio::test]
async fn rename_rls_after() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();
    cx.config
        .expect(["rustover", "component", "add", "rls-preview"])
        .await
        .is_ok();

    assert!(cx.config.exedir.join(format!("rls{EXE_SUFFIX}")).exists());
    cx.config.expect(["rls", "--version"]).await.is_ok();
}

#[tokio::test]
async fn rename_rls_add_old_name() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();
    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();

    assert!(cx.config.exedir.join(format!("rls{EXE_SUFFIX}")).exists());
    cx.config.expect(["rls", "--version"]).await.is_ok();
}

#[tokio::test]
async fn rename_rls_list() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();
    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();

    cx.config
        .expect(["rustover", "component", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rls-[HOST_TUPLE] (installed)
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn rename_rls_preview_list() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();
    cx.config
        .expect(["rustover", "component", "add", "rls-preview"])
        .await
        .is_ok();

    cx.config
        .expect(["rustover", "component", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rls-[HOST_TUPLE] (installed)
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn rename_rls_remove() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();

    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();
    cx.config.expect(["rls", "--version"]).await.is_ok();
    cx.config
        .expect(["rustover", "component", "remove", "rls"])
        .await
        .is_ok();
    cx.config
        .expect(["rls", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: 'rls[EXE]' is not installed for the toolchain 'nightly-[HOST_TUPLE]'.
...
"#]])
        .is_err();

    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();
    cx.config.expect(["rls", "--version"]).await.is_ok();
    cx.config
        .expect(["rustover", "component", "remove", "rls-preview"])
        .await
        .is_ok();
    cx.config
        .expect(["rls", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: 'rls[EXE]' is not installed for the toolchain 'nightly-[HOST_TUPLE]'.
...
"#]])
        .is_err();
}

// issue #3737
/// `~/.rustover/toolchains` is permitted to be a symlink.
#[tokio::test]
#[cfg(any(unix, windows))]
async fn toolchains_symlink() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let cwd = cx.config.current_dir();
    let test_toolchains = cwd.join("toolchains-test");
    fs::create_dir(&test_toolchains).unwrap();
    symlink_dir(&test_toolchains, &cx.config.rustoverdir.join("toolchains")).unwrap();

    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustover", "toolchain", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
nightly[..]
...
"#]])
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "uninstall", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "list"])
        .await
        .with_stdout("")
        .with_stderr(snapbox::str![[r#"
info: no installed toolchains
warn: no toolchain installed
help: run 'rustover toolchain install stable' to download the latest stable release of Rust, then name it in rust-toolchain.toml

"#]])
        .is_ok();
}

// issue #3344
/// `~/.rustover/tmp` and `~/.rustover/downloads` are permitted to be symlinks.
#[tokio::test]
#[cfg(any(unix, windows))]
async fn tmp_downloads_symlink() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    let cwd = cx.config.current_dir();

    let test_tmp = cwd.join("tmp-test");
    fs::create_dir(&test_tmp).unwrap();
    symlink_dir(&test_tmp, &cx.config.rustoverdir.join("tmp")).unwrap();

    let test_downloads = cwd.join("tmp-downloads");
    fs::create_dir(&test_downloads).unwrap();
    symlink_dir(&test_downloads, &cx.config.rustoverdir.join("downloads")).unwrap();

    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config.set_current_dist_date("2015-01-02");
    cx.config.expect(["rustover", "update"]).await.is_ok();

    assert!(cx.config.rustoverdir.join("tmp").exists());
    assert!(cx.config.rustoverdir.join("downloads").exists());
}

// issue #1169
/// A toolchain that is a stale symlink should be correctly uninstalled.
#[tokio::test]
#[cfg(any(unix, windows))]
async fn toolchain_broken_symlink() {
    let cx = CliTestContext::new(Scenario::None).await;
    // We artificially create a broken symlink toolchain -- but this can also happen "legitimately"
    // by having a proper toolchain there, using "toolchain link", and later removing the directory.
    fs::create_dir(cx.config.rustoverdir.join("toolchains")).unwrap();
    fs::create_dir(cx.config.rustoverdir.join("this-directory-does-not-exist")).unwrap();
    symlink_dir(
        &cx.config.rustoverdir.join("this-directory-does-not-exist"),
        &cx.config.rustoverdir.join("toolchains").join("test"),
    )
    .unwrap();
    fs::remove_dir(cx.config.rustoverdir.join("this-directory-does-not-exist")).unwrap();

    // Make sure this "fake install" actually worked
    cx.config
        .expect(["rustover", "toolchain", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
test

"#]])
        .is_ok();
    // Now try to uninstall it.  That should work only once.
    cx.config
        .expect(["rustover", "toolchain", "uninstall", "test"])
        .await
        .with_stderr(snapbox::str![[r#"
info: uninstalling toolchain test
info: toolchain test uninstalled
warn: no toolchain installed
help: run 'rustover toolchain install stable' to download the latest stable release of Rust, then name it in rust-toolchain.toml

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "uninstall", "test"])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: no toolchain installed for 'test'
...
"#]])
        .is_ok();
}

// issue #1297
#[tokio::test]
async fn update_unavailable_rustc() {
    let cx = CliTestContext::new(Scenario::Unavailable).await;
    cx.config.set_current_dist_date("2015-01-01");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-nightly-1)

"#]])
        .is_ok();

    // latest nightly is unavailable
    cx.config.set_current_dist_date("2015-01-02");
    // update should do nothing
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-nightly-1)

"#]])
        .is_ok();
}

// issue 2562
#[tokio::test]
async fn install_unavailable_platform() {
    let cx = CliTestContext::new(Scenario::Unavailable).await;
    cx.config.set_current_dist_date("2015-01-02");
    // explicit attempt to install should fail
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: toolchain 'nightly-[HOST_TUPLE]' is not installable
...
"#]])
        .is_err();
}

// issue #1329
#[tokio::test]
async fn install_beta_with_tag() {
    let cx = CliTestContext::new(Scenario::BetaTag).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "1.78.0-beta"])
        .await
        .is_ok();
    cx.config.pin("1.78.0-beta");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.78.0 (hash-1.78.0-beta-1.78.0)

"#]])
        .is_ok();

    cx.config
        .expect(["rustover", "toolchain", "install", "1.79.0-beta.2"])
        .await
        .is_ok();
    cx.config.pin("1.79.0-beta.2");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.79.0 (hash-1.79.0-beta.2-1.79.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn update_nightly_even_with_incompat() {
    let cx = CliTestContext::new(Scenario::MissingComponent).await;
    cx.config.set_current_dist_date("2019-09-12");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.37.0 (hash-nightly-1)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();
    cx.config.expect_component_executable("rls").await;

    // latest nightly is now one that does not have RLS
    cx.config.set_current_dist_date("2019-09-14");

    cx.config.expect_component_executable("rls").await;
    // update should bring us to latest nightly that does
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.37.0 (hash-nightly-2)

"#]])
        .is_ok();
    cx.config.expect_component_executable("rls").await;
}

#[tokio::test]
async fn nightly_backtrack_skips_missing() {
    let cx = CliTestContext::new(Scenario::MissingNightly).await;
    cx.config.set_current_dist_date("2019-09-16");
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.37.0 (hash-nightly-1)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "component", "add", "rls"])
        .await
        .is_ok();
    cx.config.expect_component_executable("rls").await;

    // rls is missing on latest, nightly is missing on second-to-latest
    cx.config.set_current_dist_date("2019-09-18");

    // update should not change nightly, and should not error
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.37.0 (hash-nightly-1)

"#]])
        .is_ok();
}

#[tokio::test]
async fn completion_rustover() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let output = cx
        .config
        .expect(["rustover", "completions", "bash", "rustover"])
        .await;
    output.is_ok();
    assert!(output.output.stdout.contains("_rustover()"));
    assert!(!output.output.stdout.contains("RUSTOVER_COMPLETE"));
}

#[tokio::test]
async fn dynamic_completion_rustover() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let output = cx
        .config
        .cmd("rustover", std::iter::empty::<&str>())
        .env("RUSTOVER_COMPLETE", "bash")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("RUSTOVER_COMPLETE=\"bash\""));
    assert!(stdout.contains("_clap_complete_rustover()"));
}

#[tokio::test]
async fn completion_cargo() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "completions", "bash", "cargo"])
        .await
        .is_ok();
}

#[tokio::test]
async fn completion_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect_ok_eq(
            &["rustover", "completions", "bash"],
            &["rustover", "completions", "bash", "rustover"],
        )
        .await;
}

#[tokio::test]
async fn completion_bad_shell() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "completions", "fake"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid value 'fake' for '<SHELL>'[..]
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "completions", "fake", "cargo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid value 'fake' for '<SHELL>'[..]
...
"#]])
        .is_err();
}

#[tokio::test]
async fn completion_bad_tool() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "completions", "bash", "fake"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid value 'fake' for '[COMMAND]'[..]
...
"#]])
        .is_err();
}

#[tokio::test]
async fn completion_cargo_unsupported_shell() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "completions", "fish", "cargo"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: cargo does not currently support completions for[..]
...
"#]])
        .is_err();
}

#[tokio::test]
async fn add_remove_component() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config.expect_component_executable("rustc").await;
    cx.config
        .expect(["rustover", "component", "remove", "rustc"])
        .await
        .is_ok();
    cx.config.expect_component_not_executable("rustc").await;
    cx.config
        .expect(["rustover", "component", "add", "rustc"])
        .await
        .is_ok();
    cx.config.expect_component_executable("rustc").await;
}

#[tokio::test]
async fn which() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path_1 = cx.config.customdir.join("custom-1");
    let path_1 = path_1.to_string_lossy();
    cx.config
        .expect(["rustover", "toolchain", "link", "custom-1", &path_1])
        .await
        .is_ok();
    cx.config.pin("custom-1");
    cx.config
        .expect(["rustover", "which", "rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/custom-1/bin/rustc[EXE]

"#]])
        .is_ok();
    let path_2 = cx.config.customdir.join("custom-2");
    let path_2 = path_2.to_string_lossy();
    cx.config
        .expect(["rustover", "toolchain", "link", "custom-2", &path_2])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+custom-2", "which", "rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/custom-2/bin/rustc[EXE]

"#]])
        .is_ok();
}

#[tokio::test]
async fn which_asking_uninstalled_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path_1 = cx.config.customdir.join("custom-1");
    let path_1 = path_1.to_string_lossy();
    cx.config
        .expect(["rustover", "toolchain", "link", "custom-1", &path_1])
        .await
        .is_ok();
    cx.config.pin("custom-1");
    cx.config
        .expect(["rustover", "which", "rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/custom-1/bin/rustc[EXE]

"#]])
        .is_ok();
    cx.config
        .expect_with_env(
            ["rustover", "+nightly", "which", "rustc"],
            [("RUSTOVER_AUTO_INSTALL", "1")],
        )
        .await
        .with_stderr(snapbox::str![[r#"
error: toolchain 'nightly-[HOST_TUPLE]' is not installed
...
"#]])
        .is_err();
}

#[tokio::test]
async fn which_asking_uninstalled_components() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let path_1 = cx.config.customdir.join("custom-1");
    let path_1 = path_1.to_string_lossy();
    cx.config
        .expect(["rustover", "toolchain", "link", "custom-1", &path_1])
        .await
        .is_ok();
    cx.config.pin("custom-1");
    cx.config
        .expect(["rustover", "which", "rustfmt"])
        .await
        .with_stderr(snapbox::str![[r#"
error: 'rustfmt' is not installed for the toolchain 'custom-1'.
[..]`rustover component add rustfmt`[..]

"#]])
        .is_err();

    let path_2 = cx.config.customdir.join("custom-2");
    let path_2 = path_2.to_string_lossy();
    cx.config
        .expect(["rustover", "toolchain", "link", "custom-2", &path_2])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+custom-2", "which", "rustfmt"])
        .await
        .with_stderr(snapbox::str![[r#"
[..]'rustfmt' is not installed for the toolchain 'custom-2'.
[..]`rustover +custom-2 component add rustfmt`[..]

"#]])
        .is_err();
}

#[tokio::test]
async fn which_unknown_binary() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path_1 = cx.config.customdir.join("custom-1");
    let path_1 = path_1.to_string_lossy();
    cx.config
        .expect(["rustover", "toolchain", "link", "custom-1", &path_1])
        .await
        .is_ok();
    cx.config.pin("custom-1");
    cx.config
        .expect(["rustover", "which", "ls"])
        .await
        .with_stderr(snapbox::str![[r#"
[..]unknown binary 'ls' in toolchain 'custom-1'

"#]])
        .is_err();
}

#[tokio::test]
async fn override_by_toolchain_on_the_command_line() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable", "nightly"])
        .await
        .is_ok();

    cx.config
        .expect(["rustover", "+stable", "which", "rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/stable-[HOST_TUPLE]/bin/rustc[EXE]

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "+nightly", "which", "rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/nightly-[HOST_TUPLE]/bin/rustc[EXE]

"#]])
        .is_ok();

    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustover", "+stable", "which", "rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/stable-[HOST_TUPLE]/bin/rustc[EXE]

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "+nightly", "which", "rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/nightly-[HOST_TUPLE]/bin/rustc[EXE]

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "+nightly", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE]

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "+foo", "which", "rustc"])
        .await
        .with_stderr(snapbox::str![[r#"
error:[..] toolchain 'foo' is not installed[..]
...
"#]])
        .is_err();
    cx.config
        .expect(["rustover", "+stable", "set", "profile", "minimal"])
        .await
        .with_stderr(snapbox::str![[r#"
info: profile set to minimal

"#]])
        .is_ok();
}

#[tokio::test]
async fn toolchain_link_then_list_verbose() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path_1 = cx.config.customdir.join("custom-1");
    let path_1 = path_1.to_string_lossy();
    cx.config
        .expect(["rustover", "toolchain", "link", "custom-1", &path_1])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "list", "-v"])
        .await
        .with_stdout(snapbox::str![[r#"
custom-1 [..]/custom-1

"#]])
        .is_ok();
}

#[tokio::test]
async fn uninstall_self_smart_guess() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "uninstall", "self"])
        .await
        .is_ok()
        .with_stderr(snapbox::str![[r#"
...
info: if you meant to uninstall rustover itself, use `rustover self uninstall`
...
"#]]);
}

// https://github.com/rust-lang/rustup/issues/4073
#[tokio::test]
async fn toolchain_install_multi_components_comma() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let components = ["rls", "rust-docs"];
    cx.config
        .expect([
            "rustover",
            "toolchain",
            "install",
            "--profile=minimal",
            "--component",
            &components.join(","),
            "nightly",
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "+nightly", "component", "list", "--installed"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rls-[HOST_TUPLE][..]
...
rust-docs-[HOST_TUPLE][..]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn rustover_updates_cargo_env_if_proxy() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config.pin("stable");

    use std::env::consts::EXE_SUFFIX;
    let proxy_path = cx
        .config
        .workdir
        .borrow()
        .join("bin")
        .join(format!("cargo{EXE_SUFFIX}"));
    let real_path = cx.config.expect(["rustover", "which", "cargo"]).await;
    real_path.is_ok();
    let real_path = &real_path.output.stdout;

    fs::create_dir_all(proxy_path.parent().unwrap()).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_file("rustover", &proxy_path).is_err() {
        // skip this test on Windows if symlinking isn't enabled.
        return;
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink("rustover", &proxy_path).unwrap();

    // If CARGO isn't set then we should not set it.
    cx.config
        .expect(["cargo", "--echo-env", "CARGO"])
        .await
        .with_stderr(snapbox::str![[r#"
...
CARGO environment variable not set[..]
...
"#]])
        .is_err();

    // If CARGO is set to a proxy then change it to the real CARGO path
    cx.config
        .expect_with_env(
            ["cargo", "--echo-env", "CARGO"],
            [("CARGO", &*proxy_path.display().to_string())],
        )
        .await
        .extend_redactions([("[REAL_PATH]", real_path)])
        .with_stderr(snapbox::str![[r#"
[REAL_PATH]
"#]])
        .is_ok();
}

#[tokio::test]
async fn rust_analyzer_proxy_uses_hosted_without_external() {
    let cx = CliTestContext::new(Scenario::RustAnalyzer).await;
    cx.config.expect(RUST_ANALYZER_SETUP_CMD).await.is_ok();
    cx.config.pin("stable");

    let real_path = cx
        .config
        .expect(["rust-analyzer", "--echo-current-exe"])
        .await;
    real_path.is_ok();
    let real_path = Path::new(real_path.output.stderr.trim());
    assert!(real_path.is_file());
}

#[tokio::test]
async fn rust_analyzer_proxy_uses_hosted_over_external() {
    let cx = CliTestContext::new(Scenario::RustAnalyzer).await;
    cx.config.expect(RUST_ANALYZER_SETUP_CMD).await.is_ok();
    cx.config.pin("stable");

    let tempdir = tempfile::Builder::new().prefix("rustover").tempdir().unwrap();
    let extern_dir = tempdir.path();
    let extern_path = &extern_dir.join("rust-analyzer");
    let real_path = cx
        .config
        .expect(["rust-analyzer", "--echo-current-exe"])
        .await;
    let real_path = Path::new(real_path.output.stderr.trim());
    fs::copy(real_path, extern_path).unwrap();

    cx.config
        .expect_with_env(
            ["rust-analyzer", "--echo-current-exe"],
            [("PATH", &*extern_dir.display().to_string())],
        )
        .await
        .extend_redactions([("[REAL_PATH]", real_path.to_owned())])
        .with_stderr(snapbox::str![[r#"
[REAL_PATH]

"#]])
        .is_ok();
}

#[tokio::test]
async fn rust_analyzer_proxy_missing_component_asks_to_add_it() {
    let cx = CliTestContext::new(Scenario::RustAnalyzer).await;
    cx.config.expect(RUST_ANALYZER_SETUP_CMD).await.is_ok();
    cx.config.pin("stable");
    cx.config
        .expect(["rustover", "component", "remove", "rust-analyzer"])
        .await
        .is_ok();

    cx.config
        .expect(["rust-analyzer", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: 'rust-analyzer[EXE]' is not installed for the toolchain 'stable-[HOST_TUPLE]'.
help: run `rustover +stable-[HOST_TUPLE] component add rust-analyzer` to install it

"#]])
        .is_err();
}

const RUST_ANALYZER_SETUP_CMD: &[&str] = &[
    "rustover",
    "toolchain",
    "install",
    "stable",
    "--profile=minimal",
    "--component=rust-analyzer",
];

#[tokio::test]
async fn warn_auto_install_on_proxy() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect_with_env(
            ["rustc", "+stable", "--version"],
            [("RUSTOVER_AUTO_INSTALL", "1")],
        )
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .with_stderr(snapbox::str![[r#"
...
warn: the missing active toolchain `stable-[HOST_TUPLE]` has been auto-installed
warn: this might cause rustover commands to take longer time to finish than expected
info: you may opt out with `RUSTOVER_AUTO_INSTALL=0` or `rustover set auto-install disable`
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn warn_auto_install_on_rustover() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect_with_env(
            ["rustover", "+stable", "run", "rustc", "--version"],
            [("RUSTOVER_AUTO_INSTALL", "1")],
        )
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .with_stderr(snapbox::str![[r#"
...
warn: the missing active toolchain `stable-[HOST_TUPLE]` has been auto-installed
warn: this might cause rustover commands to take longer time to finish than expected
info: you may opt out with `RUSTOVER_AUTO_INSTALL=0` or `rustover set auto-install disable`
...
"#]])
        .is_ok();
}
