use std::{
    env::consts::EXE_SUFFIX,
    ffi::{OsStr, OsString},
    fmt::Debug,
    fs,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    str::FromStr,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail};
use tracing::info;

use crate::{
    RustoverError,
    config::{ActiveSource, Cfg, EnsureInstalled, InstalledPath},
    dist::{
        DistOptions, PartialChannelToolchainName, TargetTuple,
        component::{Component, Components},
        prefix::InstallPrefix,
    },
    env_var,
    install::{self, UpdateStatus},
    utils,
};

mod channels;
pub(crate) use channels::ChannelToolchain;

mod names;
pub(crate) use names::{
    CustomToolchainName, Override, PartialToolchainName, PartialToolchainNameOrPath, ToolchainName,
    ToolchainNameExt, ToolchainNameOrPath, ToolchainPath,
};

/// Wait until `child` exits, or kill it after `timeout`.
///
/// `Ok(None)` means the wait timed out. If this thread cannot hear back from
/// the waiter, the child is left running and the result is also `Ok(None)`.
fn wait_for_child(mut child: Child, timeout: Duration) -> io::Result<Option<ExitStatus>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let start = Instant::now();
        let outcome = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(Some(status)),
                Ok(None) if start.elapsed() >= timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Ok(None);
                }
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Err(error) => break Err(error),
            }
        };
        let _ = tx.send(outcome);
    });
    match rx.recv_timeout(timeout + Duration::from_secs(2)) {
        Ok(outcome) => outcome,
        Err(_) => Ok(None),
    }
}

/// A toolchain installed on the local disk
#[derive(Clone, Debug)]
pub(crate) struct Toolchain<'a> {
    pub(super) cfg: &'a Cfg<'a>,
    name: ToolchainNameOrPath,
    path: PathBuf,
}

impl<'a> Toolchain<'a> {
    pub(crate) async fn from_local(
        name: ToolchainNameOrPath,
        install_if_missing: bool,
        cfg: &'a Cfg<'a>,
    ) -> anyhow::Result<EnsureInstalled<Toolchain<'a>>> {
        match Self::new(cfg, name) {
            Ok(tc) => Ok(EnsureInstalled::new(tc, UpdateStatus::Unchanged)),
            Err(RustoverError::ToolchainNotInstalled {
                name: ToolchainName::Channel(desc),
                ..
            }) if install_if_missing => {
                let options = DistOptions::new(&[], &[], &desc, cfg.get_profile()?, true, cfg)?;
                let tc = ChannelToolchain::install(options).await?;
                Ok(EnsureInstalled::new(tc.inner.into(), tc.status))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Calls Toolchain::new(), but augments the error message with more context
    /// from the ActiveSource if the toolchain isn't installed.
    pub(crate) fn with_source(
        cfg: &'a Cfg<'a>,
        name: ToolchainNameOrPath,
        source: &ActiveSource,
    ) -> anyhow::Result<Self> {
        match Self::new(cfg, name.clone()) {
            Err(RustoverError::ToolchainNotInstalled { .. }) => (),
            result => {
                return Ok(result?);
            }
        }

        let source_err = match source {
            ActiveSource::CommandLine => {
                "the +toolchain on the command line specifies an uninstalled toolchain".to_string()
            }
            ActiveSource::ToolchainFile(path) => format!(
                "the toolchain file at '{}' specifies an uninstalled toolchain",
                utils::canonicalize_path(path).display(),
            ),
        };

        Err(anyhow!(source_err).context(format!("override toolchain '{name}' is not installed")))
    }

    pub(crate) fn new(cfg: &'a Cfg<'a>, name: ToolchainNameOrPath) -> Result<Self, RustoverError> {
        let path = name.path(cfg);
        if !name.exists(cfg)? {
            return Err(match name {
                ToolchainNameOrPath::Named(name) => {
                    let is_active = matches!(cfg.active_toolchain(), Ok(Some((t, _))) if t == name);
                    RustoverError::ToolchainNotInstalled { name, is_active }
                }
                ToolchainNameOrPath::Path(name) => RustoverError::PathToolchainNotInstalled(name),
            });
        }
        Ok(Self { cfg, name, path })
    }

    pub(crate) fn name(&self) -> &ToolchainNameOrPath {
        &self.name
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// The path to a binary within the toolchain, without regard for cargo-fallback logic
    pub fn binary_file(&self, name: &str) -> PathBuf {
        let mut path = self.path.clone();
        path.push("bin");
        path.push(name.to_owned() + EXE_SUFFIX);
        path
    }

    /// Not intended to be public, but more code golf required to get it hidden.
    /// pub because of create_fallback_command
    pub fn set_env(&self, cmd: &mut Command) {
        self.set_ldpath(cmd);

        // Older versions of Cargo used a slightly different definition of
        // cargo home. Rustover does not read HOME on Windows whereas the older
        // versions of Cargo did. Rustover and Cargo should be in sync now (both
        // using the same `home` crate), but this is retained to ensure cargo
        // and rustover agree in older versions.
        if let Ok(cargo_home) = self.cfg.process.cargo_home() {
            cmd.env("CARGO_HOME", &cargo_home);
        }

        env_var::inc("RUST_RECURSION_COUNT", cmd, self.cfg.process);

        cmd.env("RUSTOVER_HOME", &self.cfg.rustover_dir);
    }

    /// Apply the appropriate LD path for a command being run from a toolchain.
    fn set_ldpath(&self, cmd: &mut Command) {
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut new_path = vec![self.path.join("lib")];

        #[cfg(not(target_os = "macos"))]
        mod sysenv {
            pub const LOADER_PATH: &str = "LD_LIBRARY_PATH";
        }
        #[cfg(target_os = "macos")]
        mod sysenv {
            // When loading and linking a dynamic library or bundle, dlopen
            // searches in LD_LIBRARY_PATH, DYLD_LIBRARY_PATH, PWD, and
            // DYLD_FALLBACK_LIBRARY_PATH.
            // In the Mach-O format, a dynamic library has an "install path."
            // Clients linking against the library record this path, and the
            // dynamic linker, dyld, uses it to locate the library.
            // dyld searches DYLD_LIBRARY_PATH *before* the install path.
            // dyld searches DYLD_FALLBACK_LIBRARY_PATH only if it cannot
            // find the library in the install path.
            // Setting DYLD_LIBRARY_PATH can easily have unintended
            // consequences.
            pub const LOADER_PATH: &str = "DYLD_FALLBACK_LIBRARY_PATH";
        }

        #[cfg(target_os = "macos")]
        if self
            .cfg
            .process
            .var_os(sysenv::LOADER_PATH)
            .filter(|x| !x.is_empty())
            .is_none()
        {
            // These are the defaults when DYLD_FALLBACK_LIBRARY_PATH isn't
            // set or set to an empty string. Since we are explicitly setting
            // the value, make sure the defaults still work.
            if let Some(home) = self.cfg.process.var_os("HOME") {
                new_path.push(PathBuf::from(home).join("lib"));
            }
            new_path.push(PathBuf::from("/usr/local/lib"));
            new_path.push(PathBuf::from("/usr/lib"));
        }

        env_var::insert_path(sysenv::LOADER_PATH, new_path, None, cmd, self.cfg.process);

        // The child must see this toolchain's binaries and, on Windows, its
        // DLLs. Those directories come first. Cargo's bin directory is appended
        // so a `cargo install` binary can still be found, without a rustover
        // proxy shadowing the toolchain.
        let path_entries = vec![self.path.join("bin")];
        let cargo_bin = self
            .cfg
            .process
            .cargo_home()
            .ok()
            .map(|cargo_home| cargo_home.join("bin"));
        env_var::insert_path("PATH", path_entries, cargo_bin, cmd, self.cfg.process);
    }

    /// Infallible function that describes the version of rustc in an installed distribution
    #[tracing::instrument(level = "trace")]
    pub fn rustc_version(&self) -> String {
        match self.create_command("rustc") {
            Ok(mut cmd) => {
                cmd.arg("--version");
                cmd.stdin(Stdio::null());
                cmd.stdout(Stdio::piped());
                cmd.stderr(Stdio::piped());
                self.set_ldpath(&mut cmd);

                // some toolchains are faulty with some combinations of platforms and
                // may fail to launch but also to timely terminate.
                // (known cases include Rust 1.3.0 through 1.10.0 in recent macOS Sierra.)
                // we guard against such cases by enforcing a reasonable timeout to read.
                let mut line1 = None;
                if let Ok(mut child) = cmd.spawn() {
                    let timeout = Duration::new(10, 0);
                    let stdout = child.stdout.take();
                    match wait_for_child(child, timeout) {
                        Ok(Some(status)) if status.success() => {
                            if let Some(out) = stdout {
                                let mut line = String::new();
                                if BufReader::new(out).read_line(&mut line).is_ok() {
                                    let lineend = line.trim_end_matches(&['\r', '\n'][..]).len();
                                    line.truncate(lineend);
                                    line1 = Some(line);
                                }
                            }
                        }
                        Ok(None) => {
                            return String::from("(timeout reading rustc version)");
                        }
                        Ok(Some(_)) | Err(_) => {}
                    }
                }

                if let Some(line1) = line1 {
                    line1
                } else {
                    String::from("(error reading rustc version)")
                }
            }
            Err(_) => String::from("(rustc does not exist)"),
        }
    }

    pub(crate) fn command(&self, binary: &str) -> anyhow::Result<Command> {
        // Should push the cargo fallback into a custom toolchain type? And then
        // perhaps a trait that create command layers on?
        if let "cargo" | "cargo.exe" = binary
            && let Some(cmd) = self.maybe_do_cargo_fallback()?
        {
            info!("`cargo` is unavailable for the active toolchain");
            info!(
                r#"falling back to "{}""#,
                Path::new(cmd.get_program()).display()
            );
            return Ok(cmd);
        }

        self.create_command(binary)
    }

    // Custom toolchains don't have cargo, so here we detect that situation and
    // try to find a different cargo.
    fn maybe_do_cargo_fallback(&self) -> anyhow::Result<Option<Command>> {
        if let ToolchainNameOrPath::Named(ToolchainName::Channel(_)) = self.name() {
            return Ok(None);
        }

        // breadcrumb in case of regression: we used to get the cargo path and
        // cargo.exe path separately, not using the binary_file helper. This may
        // matter if calling a binary with some personality that allows .exe and
        // not .exe to coexist (e.g. wine) - but that's not something we aim to
        // support : the host should always be correct.
        let cargo_path = self.binary_file("cargo");
        if cargo_path.exists() {
            return Ok(None);
        }

        let default_host_tuple = self.cfg.default_host_tuple()?;
        // XXX: This could actually consider all installed distributable
        // toolchains in principle.
        for fallback in ["nightly", "beta", "stable"] {
            let resolved =
                PartialChannelToolchainName::from_str(fallback)?.complete(&default_host_tuple)?;
            if let Ok(fallback) = ChannelToolchain::new(self.cfg, resolved) {
                let cmd = fallback.create_fallback_command("cargo", self)?;
                return Ok(Some(cmd));
            }
        }

        Ok(None)
    }

    fn create_command<T: AsRef<OsStr> + Debug>(&self, binary: T) -> Result<Command, anyhow::Error> {
        // Create the path to this binary within the current toolchain sysroot
        let binary = if let Some(binary_str) = binary.as_ref().to_str() {
            if binary_str.to_lowercase().ends_with(EXE_SUFFIX) {
                binary.as_ref().to_owned()
            } else {
                OsString::from(format!("{binary_str}{EXE_SUFFIX}"))
            }
        } else {
            // Very weird case. Non-unicode command.
            binary.as_ref().to_owned()
        };

        let bin_path = self.path.join("bin").join(&binary);
        if !utils::is_file(&bin_path) {
            let binary_lossy: String = binary.to_string_lossy().into();
            let stem = match EXE_SUFFIX {
                "" => binary_lossy.as_str(),
                suffix => binary_lossy.strip_suffix(suffix).unwrap_or(&binary_lossy),
            };
            // A missing proxy (rustc, cargo, …) must not be launched by name.
            // PATH would find this rustover and re-enter it. Any other command is
            // an ordinary program and is resolved from PATH.
            if crate::is_proxyable_tools(stem).is_ok() {
                if matches!(
                    &self.name,
                    ToolchainNameOrPath::Named(ToolchainName::Channel(_))
                ) {
                    // NOTE: This is a bit of an awkward cast from general `Toolchain` to more
                    // specialised `ChannelToolchain` which is just a newtype over the former; in
                    // theory, a `.clone()` is not needed because for `.recursion_error()` we would
                    // only need a `&ChannelToolchain`, which is safely convertible from
                    // `&Toolchain`.
                    let distributable = ChannelToolchain::try_from(self.clone())?;
                    return Err(distributable.recursion_error(binary_lossy).unwrap_err());
                } else {
                    let t = &self.name;
                    return Err(anyhow!(
                        "'{binary_lossy}' is not installed for the custom toolchain '{t}'.\nnote: this is a custom toolchain, which cannot use `rustover component add`\n\
                        help: if you built this toolchain from source, and used `rustover toolchain link`, then you may be able to build the component with `x.py`"
                    ));
                }
            }
            let mut cmd = Command::new(&binary_lossy);
            self.set_env(&mut cmd);
            return Ok(cmd);
        }
        let mut cmd = Command::new(&bin_path);
        self.set_env(&mut cmd);

        // If we're running cargo and the `CARGO` environment variable is set
        // to a rustover proxy then change `CARGO` to be the real cargo binary,
        // but only if we know the absolute path to cargo.
        // This works around an issue with old versions of cargo not updating
        // the environment variable itself.
        if Path::new(&binary).file_stem() == Some("cargo".as_ref())
            && let Some(cargo) = self.cfg.process.var_os("CARGO")
            && fs::read_link(&cargo).is_ok_and(|p| p.file_stem() == Some("rustover".as_ref()))
        {
            cmd.env("CARGO", &bin_path);
        }
        Ok(cmd)
    }

    /// Remove the toolchain from disk
    ///
    ///
    pub fn ensure_removed(cfg: &Cfg<'_>, name: ToolchainNameOrPath) -> anyhow::Result<()> {
        let path = name.path(cfg);
        let name = match name {
            ToolchainNameOrPath::Named(t) => t,
            ToolchainNameOrPath::Path(_) => bail!("Cannot remove a path based toolchain"),
        };
        let fs_modified = match name.exists(cfg)? {
            true => {
                info!("uninstalling toolchain {name}");
                let installed_paths = match &name {
                    ToolchainName::Custom(_) => Ok(vec![InstalledPath::Dir { path: &path }]),
                    ToolchainName::Channel(desc) => cfg.installed_paths(desc, &path),
                }?;
                for path in installed_paths {
                    match path {
                        InstalledPath::File { name, path } => {
                            utils::ensure_file_removed(name, &path)?
                        }
                        InstalledPath::Dir { path } => install::uninstall(path)?,
                    }
                }
                true
            }
            false => {
                // Might be a dangling symlink
                if path.is_symlink() {
                    info!("uninstalling toolchain {name}");
                    fs::remove_dir_all(&path)?;
                    true
                } else {
                    let name = name.to_string();
                    info!("no toolchain installed for '{name}'");
                    if name == "self" {
                        info!(
                            "if you meant to uninstall rustover itself, use `rustover self uninstall`"
                        );
                    }
                    false
                }
            }
        };

        if !path.is_symlink() && !path.exists() && fs_modified {
            info!("toolchain {name} uninstalled");
        }
        Ok(())
    }

    /// Get the list of installed components for any toolchain
    ///
    /// NB: An assumption is made that custom toolchains always have a `rustlib/components` file
    pub fn installed_components(&self) -> anyhow::Result<Vec<Component>> {
        let prefix = InstallPrefix::from(self.path.clone());
        Components::open(prefix)?.list()
    }

    /// Get the list of installed targets for any toolchain
    pub fn installed_targets(&self) -> anyhow::Result<Vec<TargetTuple>> {
        Ok(self
            .installed_components()?
            .into_iter()
            .filter_map(|c| {
                c.name()
                    .strip_prefix("rust-std-")
                    .map(|tuple| TargetTuple::new(tuple.to_string()))
            })
            .collect())
    }
}
