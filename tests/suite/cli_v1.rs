//! Test cases of the rustover command, using v1 manifests, mostly
//! derived from multirust/test-v2.sh

use std::fs;

use rustover::test::{CliTestContext, Scenario};

#[tokio::test]
async fn rustc_no_default_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustc"])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: rustover could not choose a version of rustc to run, because one wasn't specified explicitly, and no rust-toolchain.toml was found.
help: pass a +toolchain argument, or add a rust-toolchain.toml file.

"#]]);
}

#[tokio::test]
async fn expected_bins_exist() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn install_toolchain_from_channel() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config.pin("beta");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config.pin("stable");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn install_toolchain_from_archive() {
    let cx = CliTestContext::new(Scenario::ArchivesV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly-2015-01-01"])
        .await
        .is_ok();
    cx.config.pin("nightly-2015-01-01");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-nightly-1)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "beta-2015-01-01"])
        .await
        .is_ok();
    cx.config.pin("beta-2015-01-01");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-beta-1.1.0)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "stable-2015-01-01"])
        .await
        .is_ok();
    cx.config.pin("stable-2015-01-01");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.0.0 (hash-stable-1.0.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn install_toolchain_from_version() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "1.1.0"])
        .await
        .is_ok();
    cx.config.pin("1.1.0");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn default_existing_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: syncing channel updates for nightly-[HOST_TUPLE]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn update_channel() {
    let cx = CliTestContext::new(Scenario::ArchivesV1).await;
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
    cx.config.set_current_dist_date("2015-01-02");
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn list_toolchains() {
    let cx = CliTestContext::new(Scenario::ArchivesV1).await;
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "update", "beta-2015-01-01"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
beta-2015-01-01-[HOST_TUPLE]
nightly-[HOST_TUPLE]

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "list", "-v"])
        .await
        .with_stdout(snapbox::str![[r#"
beta-2015-01-01-[HOST_TUPLE] [..]/toolchains/beta-2015-01-01-[HOST_TUPLE]
nightly-[HOST_TUPLE] [..]/toolchains/nightly-[HOST_TUPLE]

"#]])
        .is_ok();
}

#[tokio::test]
async fn list_toolchains_with_none() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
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

#[tokio::test]
async fn remove_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "uninstall", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "list"])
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

#[tokio::test]
async fn remove_override_toolchain_err_handling() {
    let mut cx = CliTestContext::new(Scenario::SimpleV1).await;
    let tempdir = tempfile::Builder::new().prefix("rustover").tempdir().unwrap();
    let cx = cx.change_dir(tempdir.path());
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustover", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config.pin("beta");
    cx.config
        .expect(["rustover", "toolchain", "uninstall", "beta"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustc", "--version"], [("RUSTOVER_AUTO_INSTALL", "1")])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for beta-[HOST_TUPLE]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn bad_sha_on_manifest() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    let sha_file = cx
        .config
        .distdir
        .as_ref()
        .unwrap()
        .join("dist/channel-rust-nightly.sha256");
    let sha_str = fs::read_to_string(&sha_file).unwrap();
    let mut sha_bytes = sha_str.into_bytes();
    sha_bytes[..10].clone_from_slice(b"aaaaaaaaaa");
    let sha_str = String::from_utf8(sha_bytes).unwrap();
    rustover::utils::raw::write_file(&sha_file, &sha_str).unwrap();
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: checksum failed[..]
...
"#]])
        .is_err();
}

#[tokio::test]
async fn bad_sha_on_installer() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    let dir = cx.config.distdir.as_ref().unwrap().join("dist");
    for file in fs::read_dir(dir).unwrap() {
        let file = file.unwrap();
        let path = file.path();
        let filename = path.to_string_lossy();
        if filename.ends_with(".tar.gz") || filename.ends_with(".tar.xz") {
            rustover::utils::raw::write_file(&path, "xxx").unwrap();
        }
    }
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: checksum failed[..]
...
"#]])
        .is_err();
}

#[tokio::test]
async fn install_override_toolchain_from_channel() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config.pin("beta");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "stable"])
        .await
        .is_ok();
    cx.config.pin("stable");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn install_override_toolchain_from_archive() {
    let cx = CliTestContext::new(Scenario::ArchivesV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly-2015-01-01"])
        .await
        .is_ok();
    cx.config.pin("nightly-2015-01-01");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-nightly-1)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "beta-2015-01-01"])
        .await
        .is_ok();
    cx.config.pin("beta-2015-01-01");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-beta-1.1.0)

"#]])
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "stable-2015-01-01"])
        .await
        .is_ok();
    cx.config.pin("stable-2015-01-01");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.0.0 (hash-stable-1.0.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn install_override_toolchain_from_version() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "1.1.0"])
        .await
        .is_ok();
    cx.config.pin("1.1.0");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn override_overrides_default() {
    let mut cx = CliTestContext::new(Scenario::SimpleV1).await;
    let tempdir = tempfile::Builder::new().prefix("rustover").tempdir().unwrap();
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");

    let cx = cx.change_dir(tempdir.path());
    cx.config
        .expect(["rustover", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config.pin("beta");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn multiple_overrides() {
    let mut cx = CliTestContext::new(Scenario::SimpleV1).await;
    let tempdir1 = tempfile::Builder::new().prefix("rustover").tempdir().unwrap();
    let tempdir2 = tempfile::Builder::new().prefix("rustover").tempdir().unwrap();

    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    {
        let cx = cx.change_dir(tempdir1.path());
        cx.config
            .expect(["rustover", "toolchain", "install", "beta"])
            .await
            .is_ok();
        cx.config.pin("beta");
    }

    {
        let cx = cx.change_dir(tempdir2.path());
        cx.config
            .expect(["rustover", "toolchain", "install", "stable"])
            .await
            .is_ok();
        cx.config.pin("stable");
    }

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();

    {
        let cx = cx.change_dir(tempdir1.path());
        cx.config
            .expect(["rustc", "--version"])
            .await
            .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
            .is_ok();
    }

    {
        let cx = cx.change_dir(tempdir2.path());
        cx.config
            .expect(["rustc", "--version"])
            .await
            .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
            .is_ok();
    }
}

#[tokio::test]
async fn change_override() {
    let mut cx = CliTestContext::new(Scenario::SimpleV1).await;
    let tempdir = tempfile::Builder::new().prefix("rustover").tempdir().unwrap();
    let cx = cx.change_dir(tempdir.path());
    cx.config
        .expect(["rustover", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config.pin("nightly");
    cx.config
        .expect(["rustover", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config.pin("beta");
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn no_update_on_channel_when_date_has_not_changed() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] unchanged - 1.3.0 (hash-nightly-2)


"#]])
        .is_ok();
}

#[tokio::test]
async fn update_on_channel_when_date_has_changed() {
    let cx = CliTestContext::new(Scenario::ArchivesV1).await;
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
    cx.config.set_current_dist_date("2015-01-02");
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn run_command() {
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustover", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config.pin("beta");
    cx.config
        .expect(["rustover", "+nightly", "run", "rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn remove_toolchain_then_add_again() {
    // Issue brson/multirust #53
    let cx = CliTestContext::new(Scenario::SimpleV1).await;
    cx.config
        .expect(["rustover", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config.pin("beta");
    cx.config
        .expect(["rustover", "toolchain", "uninstall", "beta"])
        .await
        .is_ok();
    cx.config.expect(["rustover", "update", "beta"]).await.is_ok();
    cx.config.expect(["rustc", "--version"]).await.is_ok();
}
