//! Installation and removal of the rustover binary.
//!
//! rustover is distributed as a single binary. Installation copies that
//! binary into place. Removing it is racy on Windows because a running
//! executable cannot be deleted.
//!
//! During install (as `rustover-init`):
//!
//! * copy the self exe to $CARGO_HOME/bin
//!
//! The installer does not create proxy names, edit PATH, or download a toolchain.
//! There is no command that replaces the installed rustover binary.
//!
//! During uninstall (`rustover self uninstall`):
//!
//! * Delete `$RUSTOVER_HOME`.
//! * Delete all entries in `$CARGO_HOME` except `bin`.
//! * Delete the rustover binary, and any proxy names that are the same
//!   file, from `$CARGO_HOME/bin`.
//! * Delete `$CARGO_HOME/bin` if it is empty after uninstall.
//! * Delete `$CARGO_HOME` if it is empty after uninstall.
//!
//! Deleting the running binary during uninstall is tricky
//! and racy on Windows.

#[cfg(unix)]
use std::borrow::Cow;
use std::{
    env::{self, consts::EXE_SUFFIX},
    fmt, fs,
    io::{self, Write},
    path::{MAIN_SEPARATOR, Path, PathBuf},
    str::FromStr,
};

use anyhow::{Context, anyhow};
use clap::ValueEnum;
use itertools::Itertools;
use tracing::{error, info, trace, warn};

use crate::{
    cli::{
        common::{self, Confirm, report_error},
        errors::CliError,
        markdown::md,
    },
    config::Cfg,
    dist::{Profile, TargetTuple},
    process::Process,
    settings::SettingsFile,
    toolchain::{PartialToolchainName, Toolchain},
    utils::{self, ExitCode},
};

#[macro_use]
mod msg;

mod stage;
use stage::InstallLock;

#[cfg(unix)]
mod unix;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::complete_windows_uninstall;
#[cfg(all(windows, feature = "test"))]
pub use windows::{RUSTOVER_REGISTRY_TEST_ID, RegistryValueId, USER_PATH, get_path};
#[cfg(windows)]
use windows::{add_uninstall_registry_entry, remove_uninstall_registry_entry};

pub(crate) struct InstallOpts {
    pub default_host_tuple: Option<String>,
    pub profile: Profile,
}

impl InstallOpts {
    /// Copies the running binary to the cargo bin directory.
    ///
    /// Profile and the default host triple are recorded for later
    /// `rustover toolchain install` commands. The installer does not download
    /// a toolchain or edit PATH.
    pub(crate) async fn install(
        mut self,
        current_dir: PathBuf,
        no_prompt: bool,
        quiet: bool,
        process: &Process,
    ) -> anyhow::Result<ExitCode> {
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut exit_code = ExitCode::SUCCESS;

        self.validate(process).map_err(|e| {
            anyhow!(
                "Pre-checks for the host failed: {e:#}\n\
            Valid host tuples look something like: {}",
                TargetTuple::from_host_or_build(process)
            )
        })?;

        if process
            .var_os("RUSTOVER_INIT_SKIP_EXISTENCE_CHECKS")
            .is_none_or(|s| s != "yes")
        {
            check_existence_of_settings_file(process)?;
        }

        #[cfg(unix)]
        {
            exit_code &= unix::anti_sudo_check(no_prompt, process)?;
        }

        let mut term = process.stdout();

        #[cfg(windows)]
        windows::maybe_install_msvc(&mut term, no_prompt, quiet, &self, process).await?;

        if !no_prompt {
            let msg = pre_install_msg(process)?;

            md(&mut term, msg);
            let mut customized_install = false;
            loop {
                md(&mut term, self.display(process));
                match common::confirm_advanced(customized_install, process)? {
                    Confirm::No => {
                        info!("aborting installation");
                        return Ok(ExitCode::SUCCESS);
                    }
                    Confirm::Yes => break,
                    Confirm::Advanced => {
                        customized_install = true;
                        self.customize(process)?;
                    }
                }
            }
        }

        if let Err(e) = self.install_rust(current_dir, quiet, process).await {
            report_error(&e, process);

            // On windows, where installation happens in a console
            // that may have opened just for this purpose, give
            // the user an opportunity to see the error before the
            // window closes.
            #[cfg(windows)]
            if !no_prompt {
                windows::ensure_prompt(process)?;
            }

            return Ok(ExitCode::FAILURE);
        }

        let cargo_home = process.cargo_home()?;
        let home_dir = process.home_dir();
        let rustover_bin = cargo_home.join("bin").join(format!("rustover{EXE_SUFFIX}"));
        let msg = format!(
            post_install_msg!(),
            rustover_bin = HomeDisplay::new(&rustover_bin, home_dir.as_deref()),
        );
        md(&mut term, msg);

        #[cfg(unix)]
        warn_if_default_linker_missing(process);

        #[cfg(windows)]
        if !no_prompt {
            // On windows, where installation happens in a console
            // that may have opened just for this purpose, require
            // the user to press a key to continue.
            windows::ensure_prompt(process)?;
        }

        Ok(exit_code)
    }

    /// Copies the rustover binary and records profile and host.
    async fn install_rust(
        self,
        current_dir: PathBuf,
        quiet: bool,
        process: &Process,
    ) -> anyhow::Result<()> {
        let cargo_bin = process.cargo_home()?.join("bin");
        install_bins(process, &cargo_bin)?;

        #[cfg(windows)]
        add_uninstall_registry_entry(process)?;

        // If RUSTOVER_HOME is not set, make sure it exists
        if process.var_os("RUSTOVER_HOME").is_none() {
            let home = process
                .home_dir()
                .map(|p| p.join(".rustover"))
                .ok_or_else(|| anyhow::anyhow!("could not find home dir to put .rustover in"))?;

            fs::create_dir_all(home).context("unable to create ~/.rustover")?;
        }

        let mut cfg = Cfg::from_env(current_dir, quiet, false, process)?;
        // Record profile and host for later `rustover toolchain install`.
        // Do not download a toolchain and do not record a default.
        cfg.set_profile(self.profile)?;
        if let Some(default_host_tuple) = &self.default_host_tuple {
            info!("setting default host tuple to {}", default_host_tuple);
            cfg.set_default_host_tuple(default_host_tuple.to_owned())?;
        } else {
            info!("default host tuple is {}", cfg.default_host_tuple()?);
        }
        Ok(())
    }

    // Interactive editing of the install options
    fn customize(&mut self, process: &Process) -> anyhow::Result<()> {
        writeln!(
            process.stdout().lock(),
            "I'm going to ask you the value of each of these installation options.\n\
         You may simply press the Enter key to leave unchanged."
        )?;

        writeln!(process.stdout().lock())?;

        self.default_host_tuple = Some(common::question_str(
            "Default host tuple?",
            &self
                .default_host_tuple
                .take()
                .unwrap_or_else(|| TargetTuple::from_host_or_build(process).to_string()),
            process,
        )?);

        self.profile = <Profile as FromStr>::from_str(&common::question_str(
            &format!(
                "Profile (which tools and data to install)? ({})",
                Profile::value_variants().iter().join("/"),
            ),
            self.profile.as_str(),
            process,
        )?)?;

        Ok(())
    }

    fn validate(&self, process: &Process) -> anyhow::Result<()> {
        common::warn_if_host_is_emulated(process);

        let host_tuple = self
            .default_host_tuple
            .as_ref()
            .map(TargetTuple::new)
            .unwrap_or_else(|| TargetTuple::from_host_or_build(process));
        // Completing `stable` rejects a host tuple that cannot name a toolchain.
        let partial_channel = PartialToolchainName::from_str("stable")?;
        let resolved = partial_channel.complete(&host_tuple)?;
        trace!("Successfully resolved installation toolchain as: {resolved}");
        Ok(())
    }

    fn display(&self, process: &Process) -> String {
        format!(
            r"Current installation options:

- `  `default host tuple: `{}`
- `             `profile: `{}`
",
            self.default_host_tuple.as_ref().map_or_else(
                || TargetTuple::from_host_or_build(process),
                TargetTuple::new,
            ),
            self.profile,
        )
    }
}

/// Displays an installation path with a platform-specific home abbreviation.
struct HomeDisplay<'a> {
    path: &'a Path,
    home_prefix: Option<&'a str>,
}

impl<'a> HomeDisplay<'a> {
    fn new(path: &'a Path, home_dir: Option<&Path>) -> Self {
        match home_dir.and_then(|home| path.strip_prefix(home).ok()) {
            Some(relative) => Self {
                path: relative,
                home_prefix: Some(cfg_select! {
                    windows => "%USERPROFILE%",
                    _ => "$HOME",
                }),
            },
            None => Self {
                path,
                home_prefix: None,
            },
        }
    }
}

impl fmt::Display for HomeDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(home_prefix) = self.home_prefix {
            f.write_str(home_prefix)?;
            if !self.path.is_empty() {
                write!(f, "{MAIN_SEPARATOR}")?;
            }
        }
        self.path.display().fmt(f)
    }
}

fn check_existence_of_settings_file(process: &Process) -> anyhow::Result<()> {
    let rustover_dir = process.rustover_home()?;
    let settings_file = SettingsFile::new(rustover_dir.join("settings.toml"));
    if !utils::path_exists(&settings_file.path) {
        return Ok(());
    }
    // Warn when this directory already records a host or a profile.
    // Removed keys such as `default_toolchain` are ignored.
    let configured =
        settings_file.with(|s| Ok(s.default_host_tuple.is_some() || s.profile.is_some()))?;
    if !configured {
        return Ok(());
    }
    warn!("it looks like you have an existing rustover settings file at:");
    warn!("{}", settings_file.path.display());
    Ok(())
}

fn pre_install_msg(process: &Process) -> anyhow::Result<String> {
    let cargo_home = process.cargo_home()?;
    let rustover_bin = cargo_home.join("bin").join(format!("rustover{EXE_SUFFIX}"));
    let rustover_home = process.rustover_home()?;
    Ok(format!(
        pre_install_msg!(),
        cargo_home = cargo_home.display(),
        rustover_bin = rustover_bin.display(),
        rustover_home = rustover_home.display(),
    ))
}

#[cfg(unix)]
fn warn_if_default_linker_missing(process: &Process) {
    // Search for linker in PATH
    let Some(path) = process.var_os("PATH") else {
        warn!("unable to search PATH for a default linker");
        warn!("many Rust crates require a system C toolchain to build");
        return;
    };

    // If we have the host tuple, attempt to determine the CC/linker path that
    // `cc-rs` would use, as this is *usually* why we need a linker to invoke.
    //
    // Doing it this way allows us to correctly diagnose quirky systems like
    // solaris and illumos that use `gcc` rather than `cc` for historical reasons.
    let cc_tool = TargetTuple::from_host(process).and_then(|tuple| {
        // Fill in some dummy settings for `Build`/`Tool` to be able to properly
        // give us the metadata we want
        cc::Build::new()
            .cargo_metadata(false)
            .opt_level(0)
            .target(&tuple)
            .host(&tuple)
            .try_get_compiler()
            .ok()
    });

    let cc_binary = if let Some(cc_tool) = &cc_tool {
        Cow::Borrowed(cc_tool.path())
    } else {
        // If we don't get info from cc-rs, fall back to just looking for the literal `cc`.
        Cow::Owned(format!("cc{EXE_SUFFIX}").into())
    };

    // Search the path for the selected binary
    let found = env::split_paths(&path).any(|mut p| {
        p.push(&cc_binary);
        p.is_file()
    });

    if !found {
        let bin_disp = cc_binary.display();
        warn!("no default linker (`{bin_disp}`) was found in your PATH");
        warn!("many Rust crates require a system C toolchain to build");
    }
}

fn install_bins(process: &Process, bin_path: &Path) -> anyhow::Result<()> {
    InstallLock::lock(process)?.install_bins(bin_path)
}

/// Uninstall process:
/// 1. Remove all installed toolchains.
/// 2. Remove rustover home.
/// 3. Remove all entries in `$CARGO_HOME` except `bin`.
/// 4. Remove the rustover binary, and proxy names that are the same file.
/// 5. Try to remove $CARGO_HOME/bin directory if it's empty.
/// 6. Try to remove $CARGO_HOME directory if it's empty.
pub(crate) fn uninstall(no_prompt: bool, cfg: &Cfg<'_>) -> anyhow::Result<ExitCode> {
    if cfg!(feature = "no-self-update") {
        error!("self-uninstall is disabled for this build of rustover");
        error!("you should probably use your system package manager to uninstall rustover");
        return Ok(ExitCode::FAILURE);
    }

    let process = cfg.process;
    let cargo_home = process.cargo_home()?;

    if !cargo_home.join(format!("bin/rustover{EXE_SUFFIX}")).exists() {
        return Err(CliError::NotSelfInstalled { p: cargo_home }.into());
    }

    if !no_prompt {
        writeln!(process.stdout().lock())?;
        let msg = pre_uninstall_msg!().to_owned();
        md(&mut process.stdout(), msg);
        if !common::confirm("\nContinue? (y/N)", false, process)? {
            info!("aborting uninstallation");
            return Ok(ExitCode::SUCCESS);
        }
    }

    info!("removing toolchains");
    for toolchain in cfg.list_toolchains(true)? {
        Toolchain::ensure_removed(cfg, toolchain.into())?;
    }

    info!("removing rustover home");

    // Delete RUSTOVER_HOME
    let rustover_dir = process.rustover_home()?;
    if rustover_dir.exists() {
        utils::remove_dir("rustover_home", &rustover_dir)?;
    }

    // Delete rustover.
    #[cfg(unix)]
    clean_cargo_home(process, &cargo_home)?;
    // NOTE: On windows, this is tricky because this is *probably*
    // the running executable and on Windows can't be unlinked until
    // the process exits.
    // see: windows::{complete_windows_uninstall,spawn_uninstall_gc}
    #[cfg(windows)]
    windows::spawn_uninstall_gc(&cargo_home)?;

    info!("rustover is uninstalled");

    Ok(ExitCode::SUCCESS)
}

/// Remove rustover-owned cargo-home state.
/// This removes non-`bin` entries in `$CARGO_HOME`, removes rustover tool links and executable from
/// `$CARGO_HOME/bin`, then removes `$CARGO_HOME/bin` and `$CARGO_HOME` only if they are empty.
/// Nonempty directories are left in place.
fn clean_cargo_home(process: &Process, cargo_home: &Path) -> anyhow::Result<()> {
    let cargo_bin = cargo_home.join("bin");

    info!("removing cargo home");

    // Delete everything in CARGO_HOME except the bin directory first.
    let diriter = fs::read_dir(cargo_home).map_err(|e| CliError::ReadDirError {
        p: cargo_home.to_owned(),
        source: e,
    })?;
    for dirent in diriter {
        let dirent = dirent.map_err(|e| CliError::ReadDirError {
            p: cargo_home.to_owned(),
            source: e,
        })?;
        if dirent.file_name().to_str() != Some("bin") {
            if dirent.path().is_dir() {
                utils::remove_dir("cargo_home", &dirent.path())?;
            } else {
                utils::remove_file("cargo_home", &dirent.path())?;
            }
        }
    }

    info!("removing rustover tool links and binary");

    let rustover_path = cargo_bin.join(format!("rustover{EXE_SUFFIX}"));
    stage::remove_rustover_owned_proxies(&cargo_bin, &rustover_path)?;
    utils::remove_file("rustover_bin", &rustover_path)?;

    #[cfg(windows)]
    remove_uninstall_registry_entry(process)?;

    let cargo_bin_display = cargo_bin.display();
    info!("removing empty cargo bin directory `{cargo_bin_display}`");

    match fs::remove_dir(&cargo_bin) {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {
            warn!("keeping non-empty cargo bin directory `{cargo_bin_display}`")
        }
        Err(e) => {
            return Err(e).with_context(|| {
                format!("failed to remove cargo bin directory `{cargo_bin_display}`")
            });
        }
        Ok(()) => {
            #[cfg(not(windows))]
            let _ = process;
        }
    }

    let cargo_home_display = cargo_home.display();
    info!("removing empty cargo home directory `{cargo_home_display}`");

    match fs::remove_dir(cargo_home) {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {
            warn!("keeping non-empty cargo home directory `{cargo_home_display}`");
        }
        Err(e) => {
            return Err(e).with_context(|| {
                format!("failed to remove cargo home directory `{cargo_home_display}`")
            });
        }
        Ok(()) => {}
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, path::Path};

    use super::HomeDisplay;
    use crate::{
        process::TestProcess,
        test::{Env, test_dir},
    };

    #[test]
    fn bin_home_display() {
        let home = Path::new("/home/user");
        let cargo_bin_dir = home.join(".cargo").join("bin");
        assert_eq!(
            HomeDisplay::new(&cargo_bin_dir, Some(home)).to_string(),
            cfg_select! {
                windows => r"%USERPROFILE%\.cargo\bin",
                _ => "$HOME/.cargo/bin",
            }
        );

        let local_bin_dir = home.join(".local").join("bin");
        assert_eq!(
            HomeDisplay::new(&local_bin_dir, Some(home)).to_string(),
            cfg_select! {
                windows => r"%USERPROFILE%\.local\bin",
                _ => "$HOME/.local/bin",
            }
        );
        assert_eq!(
            HomeDisplay::new(home, Some(home)).to_string(),
            cfg_select! {
                windows => "%USERPROFILE%",
                _ => "$HOME",
            }
        );

        for bin_home in ["/opt/rust/bin", "/home/username/bin", ".cargo/bin"] {
            let bin_home = Path::new(bin_home);
            assert_eq!(
                HomeDisplay::new(bin_home, Some(home)).to_string(),
                bin_home.display().to_string()
            );
        }

        assert_eq!(
            HomeDisplay::new(&cargo_bin_dir, None).to_string(),
            cargo_bin_dir.display().to_string()
        );
    }

    #[test]
    fn install_bins_creates_cargo_home() {
        let root_dir = test_dir().unwrap();
        let cargo_home = root_dir.path().join("cargo");
        let rustover_home = root_dir.path().join("rustover");
        let mut vars = HashMap::new();
        vars.env("CARGO_HOME", cargo_home.to_string_lossy().to_string());
        vars.env("RUSTOVER_HOME", rustover_home);
        let tp = TestProcess::with_vars(vars);
        super::install_bins(&tp.process, &cargo_home.join("bin")).unwrap();
        assert!(cargo_home.exists());
    }
}
