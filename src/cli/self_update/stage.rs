use std::{
    env::consts::EXE_SUFFIX,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
};

use anyhow::Context;
use same_file::is_same_file;

use crate::{DUP_TOOLS, TOOLS, process::Process, utils};

/// Exclusive right to replace the installed rustover binary.
pub(super) struct InstallLock {
    _file: File,
}

impl InstallLock {
    pub(super) fn lock(process: &Process) -> anyhow::Result<Self> {
        let lock = Self::open(process)?;
        utils::raw::lock(&lock._file).context("failed to lock rustover binary replacement")?;
        Ok(lock)
    }

    fn open(process: &Process) -> anyhow::Result<Self> {
        let directory = stage_root(process)?;
        utils::ensure_dir_exists("rustover install", &directory)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            // The file exists only to be locked; never touch its contents.
            .truncate(false)
            .open(directory.join(INSTALL_LOCK_FILE))
            .context("failed to open rustover install lock")?;

        Ok(Self { _file: file })
    }

    /// Installs the running executable as `rustover` in `bin_path`.
    ///
    /// Proxy names such as `cargo` and `rustc` are not created. Names that are
    /// already the same file as the installed rustover are removed first, so a
    /// reinstall does not leave those names running the previous executable.
    pub(super) fn install_bins(&self, bin_path: &Path) -> anyhow::Result<()> {
        self.install_bins_from(&utils::current_exe()?, bin_path)
    }

    fn install_bins_from(&self, this_exe_path: &Path, bin_path: &Path) -> anyhow::Result<()> {
        let rustover_path = bin_path.join(format!("rustover{EXE_SUFFIX}"));
        utils::ensure_dir_exists("bin", bin_path)?;

        // Stage the new binary as a sibling of the installed one, so that
        // publishing it below is a rename within a single directory.
        let pending = tempfile::Builder::new()
            .prefix(PENDING_BINARY_PREFIX)
            .tempfile_in(bin_path)
            .context("failed to reserve a pending rustover binary")?
            .into_temp_path();

        // TempPath reserves a unique name, but preserving a source symlink requires
        // an absent destination rather than an existing empty file.
        fs::remove_file(&pending).context("failed to prepare the pending rustover path")?;
        utils::copy_file_symlink_to_source(this_exe_path, &pending)?;
        utils::make_executable(&pending)?;
        if !fs::symlink_metadata(&pending)?.file_type().is_symlink() {
            OpenOptions::new()
                .write(true)
                .open(&pending)
                .and_then(|file| file.sync_all())
                .context("failed to sync the pending rustover binary")?;
        }

        // Identify proxies while they still share the installed rustover file.
        // Publishing the new binary replaces that directory entry, and the old
        // names would otherwise keep the previous executable.
        remove_rustover_owned_proxies(bin_path, &rustover_path)?;
        replace_rustover_binary(&pending, &rustover_path)?;
        Ok(())
    }
}

/// Removes proxy names in `bin_path` that are the same file as `rustover_path`.
///
/// A missing rustover, or a tool that is a different file, is left in place.
pub(super) fn remove_rustover_owned_proxies(
    bin_path: &Path,
    rustover_path: &Path,
) -> anyhow::Result<()> {
    for tool in TOOLS.iter().chain(DUP_TOOLS.iter()) {
        let proxy_path = bin_path.join(format!("{tool}{EXE_SUFFIX}"));
        if is_same_file(&proxy_path, rustover_path).unwrap_or(false) {
            utils::remove_file("rustover tool proxy", &proxy_path)?;
        }
    }
    Ok(())
}

fn replace_rustover_binary(replacement: &Path, rustover: &Path) -> anyhow::Result<()> {
    // `rename` replaces an existing destination in one step on every platform,
    // so a failure here leaves the installed rustover untouched. The copy fallback
    // is disabled because it would break that guarantee; it is never needed,
    // since the replacement lives in the same directory as the target.
    utils::rename("rustover", replacement, rustover, false)?;
    // Make the rename durable. Windows has no directory handle to sync.
    #[cfg(unix)]
    File::open(
        rustover
            .parent()
            .context("installed rustover binary has no parent directory")?,
    )
    .and_then(|directory| directory.sync_all())
    .context("failed to sync rustover binary directory")?;

    Ok(())
}

fn stage_root(process: &Process) -> anyhow::Result<PathBuf> {
    Ok(process.rustover_home()?.join(INSTALL_DIRECTORY))
}

const INSTALL_DIRECTORY: &str = "install-lock";
const INSTALL_LOCK_FILE: &str = "install.lock";
const PENDING_BINARY_PREFIX: &str = ".rustover-pending-";

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::{
        process::TestProcess,
        test::{Env, test_dir},
    };

    #[tokio::test]
    async fn install_lock_is_global() {
        let root = test_dir().unwrap();
        let process = test_process(root.path());
        let lock = InstallLock::lock(&process.process).unwrap();
        let contender = OpenOptions::new()
            .read(true)
            .write(true)
            .open(
                stage_root(&process.process)
                    .unwrap()
                    .join(INSTALL_LOCK_FILE),
            )
            .unwrap();

        assert!(matches!(
            utils::raw::try_lock(&contender),
            Err(fs::TryLockError::WouldBlock)
        ));
        drop(lock);
        utils::raw::try_lock(&contender).unwrap();
    }

    #[tokio::test]
    async fn install_bins_preserves_existing_rustover_if_source_disappears() {
        let root = test_dir().unwrap();
        let process = test_process(root.path());
        let rustover = root.path().join(format!("cargo/bin/rustover{EXE_SUFFIX}"));
        fs::create_dir_all(rustover.parent().unwrap()).unwrap();
        fs::write(&rustover, "old rustover").unwrap();

        InstallLock::lock(&process.process)
            .unwrap()
            .install_bins_from(
                &root.path().join("missing-updater"),
                rustover.parent().unwrap(),
            )
            .unwrap_err();

        assert_eq!(fs::read_to_string(rustover).unwrap(), "old rustover");
    }

    #[test]
    fn failed_replace_preserves_existing_rustover() {
        let root = test_dir().unwrap();
        let rustover = root.path().join(format!("rustover{EXE_SUFFIX}"));
        fs::write(&rustover, "old rustover").unwrap();

        replace_rustover_binary(&root.path().join("missing"), &rustover).unwrap_err();

        assert_eq!(fs::read_to_string(rustover).unwrap(), "old rustover");
    }

    #[test]
    fn replace_publishes_pending_rustover() {
        let root = test_dir().unwrap();
        let rustover = root.path().join(format!("rustover{EXE_SUFFIX}"));
        let pending = root.path().join("pending");
        fs::write(&rustover, "old rustover").unwrap();
        fs::write(&pending, "new rustover").unwrap();

        replace_rustover_binary(&pending, &rustover).unwrap();

        assert_eq!(fs::read_to_string(rustover).unwrap(), "new rustover");
        assert!(!pending.exists());
    }

    #[test]
    fn install_bins_removes_hardlinked_proxy_names() {
        let root = test_dir().unwrap();
        let process = test_process(root.path());
        let bin = root.path().join("cargo/bin");
        fs::create_dir_all(&bin).unwrap();
        let rustover = bin.join(format!("rustover{EXE_SUFFIX}"));
        let cargo = bin.join(format!("cargo{EXE_SUFFIX}"));
        let rustc = bin.join(format!("rustc{EXE_SUFFIX}"));
        let rustfmt = bin.join(format!("rustfmt{EXE_SUFFIX}"));
        fs::write(&rustover, "old rustover").unwrap();
        fs::hard_link(&rustover, &cargo).unwrap();
        fs::hard_link(&rustover, &rustc).unwrap();
        fs::write(&rustfmt, "user rustfmt").unwrap();
        let source = root.path().join("new-rustover");
        fs::write(&source, "new rustover").unwrap();

        InstallLock::lock(&process.process)
            .unwrap()
            .install_bins_from(&source, &bin)
            .unwrap();

        assert_eq!(fs::read_to_string(&rustover).unwrap(), "new rustover");
        assert!(!cargo.exists());
        assert!(!rustc.exists());
        assert_eq!(fs::read_to_string(&rustfmt).unwrap(), "user rustfmt");
        assert!(!bin.join(format!("rustdoc{EXE_SUFFIX}")).exists());
    }

    fn test_process(root: &Path) -> TestProcess {
        let mut vars = HashMap::new();
        vars.env("HOME", root);
        vars.env("CARGO_HOME", root.join("cargo"));
        vars.env("RUSTOVER_HOME", root.join("rustover"));
        TestProcess::with_vars(vars)
    }
}
