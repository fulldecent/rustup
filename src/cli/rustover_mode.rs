use std::{
    env::consts::EXE_SUFFIX,
    fmt, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitStatus,
    str::FromStr,
    sync::Arc,
};

use anstream::ColorChoice;
use anstyle::Style;
use anyhow::{Context as _, Error, anyhow, bail};
use clap::{
    Args, CommandFactory, Parser, Subcommand, ValueEnum,
    builder::{PossibleValue, ValueHint},
};
use clap_complete::Shell;
use futures_util::stream::StreamExt;
use serde::Serialize;
use tokio::sync::Semaphore;
use tracing::{info, warn};
use tracing_subscriber::{EnvFilter, Registry, reload::Handle};

use crate::{
    cli::{
        common::{self, PackageUpdate, report_error, update_console_filter},
        completions,
        help::{
            check_help, completions_help, official_toolchain_arg_help, resolvable_toolchain_arg_help,
            run_help, rustover_help, show_active_toolchain_help, show_help, toolchain_help,
            toolchain_install_help, toolchain_link_help, update_help,
        },
        style::{self, ERROR, GOOD, WARN},
        self_update,
    },
    command, component_for_bin,
    config::{ActiveSource, Cfg, EnsureInstalled, OverrideFile, no_toolchain_error},
    dist::{
        DistOptions, PartialChannelToolchainName, Profile, Switch, TargetTuple,
        download::DownloadCfg,
        manifest::{Component, ManifestWithHash},
    },
    errors::RustoverError,
    install::{InstallMethod, UpdateStatus},
    process::Process,
    toolchain::{
        ChannelToolchain, CustomToolchainName, Override, PartialToolchainName,
        PartialToolchainNameOrPath, Toolchain, ToolchainNameExt, ToolchainNameOrPath,
        ToolchainPath,
    },
    utils::{self, ExitCode},
};

const TOOLCHAIN_OVERRIDE_ERROR: &str = "To override the toolchain using the 'rustover +toolchain' syntax, \
                        make sure to prefix the toolchain override with a '+'";

fn handle_epipe(res: anyhow::Result<ExitCode>) -> anyhow::Result<ExitCode> {
    match res {
        Err(e) => {
            let root = e.root_cause();
            if let Some(io_err) = root.downcast_ref::<io::Error>()
                && io_err.kind() == io::ErrorKind::BrokenPipe
            {
                return Ok(ExitCode::SUCCESS);
            }
            Err(e)
        }
        res => res,
    }
}

/// The Rust toolchain installer
#[derive(Debug, Parser)]
#[command(
    name = "rustover",
    bin_name = "rustover[EXE]",
    version = common::version(),
    before_help = format!("rustover {}", common::version()),
    after_help = rustover_help(),
    styles = style::CLAP_STYLING,
)]
pub(super) struct Rustover {
    /// Set log level to 'DEBUG' if 'RUSTOVER_LOG' is unset
    #[arg(short, long, conflicts_with = "quiet")]
    verbose: bool,

    /// Disable progress output, set log level to 'WARN' if 'RUSTOVER_LOG' is unset
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,

    /// Release channel (e.g. +stable) or custom toolchain to set override
    #[arg(
        name = "+toolchain",
        value_parser = plus_toolchain_value_parser,
        value_hint = ValueHint::Other,
    )]
    plus_toolchain: Option<Override<PartialToolchainNameOrPath>>,

    #[command(subcommand)]
    subcmd: Option<RustoverSubcmd>,
}

fn plus_toolchain_value_parser(
    s: &str,
) -> clap::error::Result<Override<PartialToolchainNameOrPath>> {
    use clap::{Error, error::ErrorKind};
    if let Some(stripped) = s.strip_prefix('+') {
        Override::<PartialToolchainNameOrPath>::from_str(stripped)
            .map_err(|e| Error::raw(ErrorKind::InvalidValue, e))
    } else {
        Err(Error::raw(
            ErrorKind::InvalidSubcommand,
            format!(
                "\"{s}\" is not a valid subcommand, so it was interpreted as a toolchain name, but it is also invalid. {TOOLCHAIN_OVERRIDE_ERROR}"
            ),
        ))
    }
}

#[derive(Debug, Subcommand)]
#[command(name = "rustover", bin_name = "rustover[EXE]")]
enum RustoverSubcmd {
    /// Dump information about the build
    #[command(hide = true)]
    DumpTestament,

    /// Install, uninstall, or list toolchains
    Toolchain {
        #[command(subcommand)]
        subcmd: ToolchainSubcmd,
    },

    /// Print the toolchain selected for the current directory
    #[command(alias = "resolve", after_help = show_help())]
    Show {
        #[command(subcommand)]
        subcmd: Option<ShowSubcmd>,
    },

    /// Update Rust toolchains
    #[command(after_help = update_help())]
    Update {
        /// Toolchain name, such as 'stable', 'nightly', or '1.8.0'. For more information see `rustover help toolchain`
        #[arg(num_args = 1.., value_parser = update_toolchain_value_parser)]
        toolchain: Vec<PartialChannelToolchainName>,

        /// Allow downgrading the toolchain
        #[arg(long)]
        allow_downgrade: bool,

        /// Force an update, even if some components are missing
        #[arg(long)]
        force: bool,

        /// Install toolchains that require an emulator. See https://github.com/rust-lang/rustup/wiki/Non-host-toolchains
        #[arg(long)]
        force_non_host: bool,

        /// Indicate update status via exit code
        #[arg(long)]
        check: bool,
    },

    /// Check for updates to Rust toolchains
    #[command(after_help = check_help())]
    Check,

    /// Modify a toolchain's supported targets
    Target {
        #[command(subcommand)]
        subcmd: TargetSubcmd,
    },

    /// Modify a toolchain's installed components
    Component {
        #[command(subcommand)]
        subcmd: ComponentSubcmd,
    },

    /// Run a command under a toolchain
    #[command(after_help = run_help(), trailing_var_arg = true)]
    Run {
        /// Program to run, and its arguments
        #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    /// Display which binary will be run for a given command
    Which { command: String },

    /// Modify the rustover installation
    Self_ {
        #[command(subcommand)]
        subcmd: SelfSubcmd,
    },

    /// Alter rustover settings
    Set {
        #[command(subcommand)]
        subcmd: SetSubcmd,
    },

    /// Generate tab-completion scripts for your shell
    #[command(after_help = completions_help(), arg_required_else_help = true)]
    Completions {
        shell: Shell,

        #[arg(default_value = "rustover")]
        command: CompletionCommand,
    },
}

fn update_toolchain_value_parser(s: &str) -> anyhow::Result<PartialChannelToolchainName> {
    PartialChannelToolchainName::from_str(s)
}

impl RustoverSubcmd {
    fn allow_auto_install(&self) -> bool {
        match self {
            // `run` executes the active toolchain, so auto-installing it when missing may be
            // reasonable depending on the user's decision.
            Self::Run { .. } => true,

            // These subcommands don't require the active toolchain, so auto-installing it should be
            // disabled to avoid surprises.
            Self::Check { .. }
            | Self::Completions { .. }
            | Self::Component { .. }
            | Self::DumpTestament
            | Self::Self_ { .. }
            | Self::Set { .. }
            | Self::Show { .. }
            | Self::Target { .. }
            | Self::Toolchain { .. }
            | Self::Update { .. }
            | Self::Which { .. } => false,
        }
    }

    /// Returns whether rustover should warn about having no installed toolchains.
    fn should_warn_empty_setup(&self) -> bool {
        match self {
            // These subcommands are not about toolchains, so the hint would be noise.
            Self::Completions { .. } | Self::DumpTestament | Self::Self_ { .. } => false,

            // For all other subcommands, the hint may be useful if rustover is still unusable after
            // the command has completed.
            Self::Check { .. }
            | Self::Component { .. }
            | Self::Run { .. }
            | Self::Set { .. }
            | Self::Show { .. }
            | Self::Target { .. }
            | Self::Toolchain { .. }
            | Self::Update { .. }
            | Self::Which { .. } => true,
        }
    }
}

#[derive(Debug, Subcommand)]
enum ShowSubcmd {
    /// Show the active toolchain
    #[command(after_help = show_active_toolchain_help())]
    ActiveToolchain {
        /// Enable verbose output with rustc information
        #[arg(short, long)]
        verbose: bool,
    },

    /// Display the computed value of RUSTOVER_HOME
    Home,

    /// Show the default profile used for the `rustover toolchain install` command
    Profile,
}

#[derive(Debug, Subcommand)]
#[command(
    arg_required_else_help = true,
    subcommand_required = true,
    after_help = toolchain_help(),
)]
enum ToolchainSubcmd {
    /// List installed toolchains
    List {
        /// Enable verbose output with toolchain information
        #[arg(short, long)]
        verbose: bool,

        /// Force the output to be a single column
        #[arg(short, long, conflicts_with = "verbose")]
        quiet: bool,
    },

    /// Install or update the given toolchains, or by default the active toolchain
    #[command(after_help = toolchain_install_help())]
    Install {
        #[command(flatten)]
        opts: UpdateOpts,
    },

    /// Uninstall the given toolchains
    Uninstall {
        #[command(flatten)]
        opts: UninstallOpts,
    },

    /// Create a custom toolchain by symlinking to a directory
    #[command(after_help = toolchain_link_help())]
    Link {
        /// Custom toolchain name
        toolchain: CustomToolchainName,

        /// Path to the directory
        path: PathBuf,
    },

    /// Remove a linked custom toolchain name
    Unlink {
        /// Custom toolchain name
        toolchain: CustomToolchainName,
    },

    /// Write the active toolchain as an override file
    Pin {
        /// Write the toolchain name with host tuple
        #[arg(long)]
        qualified: bool,
    },
}

#[derive(Debug, Default, Args)]
struct UpdateOpts {
    #[arg(
        help = official_toolchain_arg_help(),
        num_args = 1..,
    )]
    toolchain: Vec<PartialChannelToolchainName>,

    #[arg(long, value_enum)]
    profile: Option<Profile>,

    /// Comma-separated list of components to be added on installation
    #[arg(short, long, value_delimiter = ',')]
    component: Vec<String>,

    /// Comma-separated list of targets to be added on installation
    #[arg(short, long, value_delimiter = ',')]
    target: Vec<String>,

    /// Don't try to update the installed toolchain
    #[arg(long)]
    no_update: bool,

    /// Force an update, even if some components are missing
    #[arg(long)]
    force: bool,

    /// Allow rustover to downgrade the toolchain to satisfy your component choice
    #[arg(long)]
    allow_downgrade: bool,

    /// Install toolchains that require an emulator. See https://github.com/rust-lang/rustup/wiki/Non-host-toolchains
    #[arg(long)]
    force_non_host: bool,

    /// Indicate update status via exit code
    #[arg(long)]
    check: bool,
}

#[derive(Debug, Default, Args)]
struct UninstallOpts {
    #[arg(
        help = resolvable_toolchain_arg_help(),
        required = true,
        num_args = 1..,
    )]
    toolchain: Vec<PartialToolchainName>,
}

#[derive(Debug, Subcommand)]
#[command(arg_required_else_help = true, subcommand_required = true)]
enum TargetSubcmd {
    /// List installed and available targets
    List {
        /// List only installed targets
        #[arg(long)]
        installed: bool,

        /// Force the output to be a single column
        #[arg(long, short)]
        quiet: bool,
    },

    /// Add a target to a Rust toolchain
    #[command(alias = "install")]
    Add {
        /// List of targets to install; "all" installs all available targets
        #[arg(required = true, num_args = 1..)]
        target: Vec<String>,
    },

    /// Remove a target from a Rust toolchain
    #[command(aliases = ["uninstall", "rm", "delete", "del"])]
    Remove {
        /// List of targets to uninstall
        #[arg(required = true, num_args = 1..)]
        target: Vec<TargetTuple>,
    },
}

#[derive(Debug, Subcommand)]
#[command(arg_required_else_help = true, subcommand_required = true)]
enum ComponentSubcmd {
    /// List installed and available components
    List {
        /// List only installed components
        #[arg(long)]
        installed: bool,

        /// Force the output to be a single column
        #[arg(long, short)]
        quiet: bool,
    },

    /// Add a component to a Rust toolchain
    Add {
        #[arg(required = true, num_args = 1..)]
        component: Vec<String>,

        #[arg(long)]
        target: Option<String>,
    },

    /// Remove a component from a Rust toolchain
    #[command(aliases = ["uninstall", "rm", "delete", "del"])]
    Remove {
        #[arg(required = true, num_args = 1..)]
        component: Vec<String>,

        #[arg(long)]
        target: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
#[command(
    name = "self",
    arg_required_else_help = true,
    subcommand_required = true
)]
enum SelfSubcmd {
    /// Uninstall rustover
    Uninstall {
        /// Disable confirmation prompt
        #[arg(short = 'y', long = "yes")]
        no_prompt: bool,
    },
}

#[derive(Debug, Subcommand)]
#[command(arg_required_else_help = true, subcommand_required = true)]
enum SetSubcmd {
    /// The tuple used to identify toolchains when not specified
    DefaultHost { host_tuple: String },

    /// The default components installed with a toolchain
    Profile {
        #[arg(value_enum, default_value_t)]
        profile_name: Profile,
    },

    /// The auto toolchain install mode
    AutoInstall {
        #[arg(value_enum, default_value_t)]
        auto_install_mode: Switch,
    },

    /// The new stable release hint mode
    ReleaseHint {
        #[arg(value_enum, default_value_t)]
        release_hint_mode: Switch,
    },
}

#[tracing::instrument(level = "trace", fields(args = format!("{:?}", process.args_os().collect::<Vec<_>>())), skip(process, console_filter))]
pub async fn main(
    current_dir: PathBuf,
    process: &Process,
    console_filter: Handle<EnvFilter, Registry>,
) -> anyhow::Result<ExitCode> {
    let cfg = &mut Cfg::from_env(current_dir, true, false, process)?;
    clap_complete::CompleteEnv::with_factory(|| completions::rustover_command(cfg))
        .var("RUSTOVER_COMPLETE")
        .bin("rustover")
        .complete();

    use clap::error::ErrorKind::*;
    let matches = match Rustover::try_parse_from(process.args_os()) {
        Ok(matches) => matches,
        Err(err) if err.kind() == DisplayHelp => {
            write!(process.stdout().lock(), "{}", err.render().ansi())?;
            return Ok(ExitCode::SUCCESS);
        }
        Err(err) if err.kind() == DisplayVersion => {
            write!(process.stdout().lock(), "{}", err.render().ansi())?;
            display_version(cfg).await?;
            return Ok(ExitCode::SUCCESS);
        }
        Err(err) => {
            if [
                InvalidSubcommand,
                UnknownArgument,
                DisplayHelpOnMissingArgumentOrSubcommand,
            ]
            .contains(&err.kind())
            {
                write!(process.stdout().lock(), "{}", err.render().ansi())?;
            } else {
                write!(process.stderr().lock(), "{}", err.render().ansi())?;
            }
            return Ok(ExitCode::FAILURE);
        }
    };

    update_console_filter(process, &console_filter, matches.quiet, matches.verbose);

    let Some(subcmd) = matches.subcmd else {
        let help = Rustover::command().render_long_help();
        writeln!(process.stderr().lock(), "{}", help.ansi())?;
        return Ok(ExitCode::FAILURE);
    };

    cfg.quiet = matches.quiet;
    cfg.allow_auto_install = subcmd.allow_auto_install();
    cfg.toolchain_override = matches.plus_toolchain;

    let should_warn = subcmd.should_warn_empty_setup();

    let should_notify = !matches.quiet && !matches!(subcmd, RustoverSubcmd::Update { .. });

    let exit_code = match subcmd {
        RustoverSubcmd::DumpTestament => common::dump_testament(process),
        RustoverSubcmd::Show { subcmd } => handle_epipe(match subcmd {
            None => show(cfg),
            Some(ShowSubcmd::ActiveToolchain { verbose }) => {
                show_active_toolchain(cfg, verbose).await
            }
            Some(ShowSubcmd::Home) => show_rustover_home(cfg),
            Some(ShowSubcmd::Profile) => {
                writeln!(process.stdout().lock(), "{}", cfg.get_profile()?)?;
                Ok(ExitCode::SUCCESS)
            }
        }),
        RustoverSubcmd::Update {
            toolchain,
            allow_downgrade,
            force,
            force_non_host,
            check,
        } => {
            update(
                cfg,
                UpdateOpts {
                    toolchain,
                    allow_downgrade,
                    force,
                    force_non_host,
                    check,
                    ..UpdateOpts::default()
                },
                false,
            )
            .await
        }
        RustoverSubcmd::Toolchain { subcmd } => match subcmd {
            ToolchainSubcmd::Install { opts } => update(cfg, opts, true).await,
            ToolchainSubcmd::List { verbose, quiet } => {
                handle_epipe(common::list_toolchains(cfg, verbose, quiet).await)
            }
            ToolchainSubcmd::Link { toolchain, path } => {
                toolchain_link(cfg, &toolchain, &path).await
            }
            ToolchainSubcmd::Unlink { toolchain } => toolchain_unlink(cfg, &toolchain),
            ToolchainSubcmd::Uninstall { opts } => toolchain_remove(cfg, opts).await,
            ToolchainSubcmd::Pin { qualified } => pin_active_toolchain(qualified, cfg),
        },
        RustoverSubcmd::Check => check_updates(cfg).await,
        RustoverSubcmd::Target { subcmd } => match subcmd {
            TargetSubcmd::List { installed, quiet } => {
                handle_epipe(target_list(cfg, installed, quiet).await)
            }
            TargetSubcmd::Add { target } => target_add(cfg, target).await,
            TargetSubcmd::Remove { target } => target_remove(cfg, target).await,
        },
        RustoverSubcmd::Component { subcmd } => match subcmd {
            ComponentSubcmd::List { installed, quiet } => {
                handle_epipe(component_list(cfg, installed, quiet).await)
            }
            ComponentSubcmd::Add { component, target } => {
                component_add(cfg, component, target).await
            }
            ComponentSubcmd::Remove { component, target } => {
                component_remove(cfg, component, target).await
            }
        },
        RustoverSubcmd::Run { args } => run(cfg, args).await.map(ExitCode::from),
        RustoverSubcmd::Which { command } => which(cfg, &command).await,
        RustoverSubcmd::Self_ { subcmd } => match subcmd {
            SelfSubcmd::Uninstall { no_prompt } => self_update::uninstall(no_prompt, cfg),
        },
        RustoverSubcmd::Set { subcmd } => match subcmd {
            SetSubcmd::DefaultHost { host_tuple } => cfg
                .set_default_host_tuple(host_tuple)
                .map(|_| ExitCode::SUCCESS),
            SetSubcmd::Profile { profile_name } => {
                cfg.set_profile(profile_name).map(|_| ExitCode::SUCCESS)
            }
            SetSubcmd::AutoInstall { auto_install_mode } => cfg
                .set_auto_install(auto_install_mode)
                .map(|_| ExitCode::SUCCESS),
            SetSubcmd::ReleaseHint { release_hint_mode } => cfg
                .set_release_hint(release_hint_mode)
                .map(|_| ExitCode::SUCCESS),
        },
        RustoverSubcmd::Completions { shell, command } => {
            output_completion_script(shell, command, process)
        }
    }?;

    if should_warn && cfg.list_toolchains(true)?.is_empty() {
        warn!(
            "no toolchain installed\nhelp: run 'rustover toolchain install stable' to download the latest stable release of Rust, then name it in rust-toolchain.toml"
        );
    }

    if should_notify && let Err(e) = cfg.notify_release() {
        warn!("could not check if there is a new Rust release: {e}");
    }

    Ok(exit_code)
}

async fn check_updates(cfg: &Cfg<'_>) -> anyhow::Result<ExitCode> {
    let t = cfg.process.stdout();
    let use_colors = matches!(t.color_choice(), ColorChoice::Auto | ColorChoice::Always);
    let mut update_available = false;
    let channels = cfg.list_tracking_channels()?;
    let channels_len = channels.len();

    // Check updates for all channels unless `RUSTOVER_CONCURRENT_DOWNLOADS` is set to 1,
    // since the overhead of spawning many concurrent tasks here is acceptable.
    let concurrent_downloads = match cfg.process.concurrent_downloads() {
        Some(1) => 1,
        Some(_) | None => channels_len,
    };

    let (bold, error, good, warn) = if use_colors {
        (Style::new().bold(), ERROR, GOOD, WARN)
    } else {
        Default::default()
    };

    // Ensure that `.buffered()` is never called with 0 as this will cause a hang.
    // See: https://github.com/rust-lang/futures-rs/pull/1194#discussion_r209501774
    if channels_len > 0 {
        let semaphore = Arc::new(Semaphore::new(concurrent_downloads));
        let channels = tokio_stream::iter(channels)
            .map(|distributable| {
                let bold = bold;
                let error = error;
                let good = good;
                let warn = warn;
                let sem = semaphore.clone();
                async move {
                    let _permit = sem.acquire().await.unwrap();
                    let msg = format!("{bold}{} - {bold:#}", distributable.desc());
                    let current_version = distributable.show_version()?;
                    let dist_version = match distributable.fetch_dist_manifest().await? {
                        Some(ManifestWithHash { manifest, .. }) => {
                            Some(manifest.get_rust_version()?.to_string())
                        }
                        None => None,
                    };
                    let mut update_a = false;
                    let message = match (current_version, dist_version) {
                        (None, None) => {
                            let status = "cannot identify installed or update versions";
                            format!("{msg}{error}{status}{error:#}")
                        }
                        (Some(cv), None) => {
                            let status = "up to date";
                            format!("{msg}{good}{status}{good:#}: {cv}")
                        }
                        (Some(cv), Some(dv)) => {
                            let status = "update available";
                            update_a = true;
                            format!("{msg}{warn}{status}{warn:#}: {cv} -> {dv}")
                        }
                        (None, Some(dv)) => {
                            let status = "update available";
                            update_a = true;
                            format!("{msg}{warn}{status}{warn:#}: (unknown version) -> {dv}")
                        }
                    };
                    Ok::<(bool, String), Error>((update_a, message))
                }
            })
            .buffered(concurrent_downloads)
            .collect::<Vec<_>>()
            .await;

        let t = cfg.process.stdout();
        for result in channels {
            let (update_a, message) = result?;
            if update_a {
                update_available = true;
            }
            writeln!(t.lock(), "{message}")?;
        }
    }

    Ok(if update_available {
        ExitCode::UPDATES_AVAILABLE
    } else {
        ExitCode::SUCCESS
    })
}

async fn update(
    cfg: &mut Cfg<'_>,
    opts: UpdateOpts,
    ensure_active_toolchain: bool,
) -> anyhow::Result<ExitCode> {
    let mut exit_code = ExitCode::SUCCESS;

    common::warn_if_host_is_emulated(cfg.process);
    let force_non_host = opts.force_non_host;
    cfg.profile_override = opts.profile;

    let cfg = &cfg;
    if cfg.get_profile()? == Profile::Complete {
        warn!("{}", common::WARN_COMPLETE_PROFILE);
    }

    let names = opts.toolchain;
    if !names.is_empty() {
        for name in names {
            // This needs another pass to fix it all up
            if !name.target.is_empty() {
                let host_arch = TargetTuple::from_host_or_build(cfg.process);
                let target_tuple = name.clone().complete(&host_arch)?.target;
                common::check_non_host_toolchain(
                    name.to_string(),
                    &host_arch,
                    &target_tuple,
                    force_non_host,
                )?;
            }
            let desc = name.clone().complete(&cfg.default_host_tuple()?)?;

            let components = opts.component.iter().map(|s| &**s).collect::<Vec<_>>();
            let targets = opts.target.iter().map(|s| &**s).collect::<Vec<_>>();
            let dist_opts = DistOptions::new(
                &components,
                &targets,
                &desc,
                cfg.get_profile()?,
                opts.force,
                cfg,
            )?;

            let status = match ChannelToolchain::new(cfg, desc.clone()) {
                Ok(d) => {
                    if !opts.no_update {
                        InstallMethod::Dist(dist_opts.for_update(&d, opts.allow_downgrade))
                            .install(None)
                            .await?
                    } else {
                        UpdateStatus::Unchanged
                    }
                }
                Err(RustoverError::ToolchainNotInstalled { .. }) => {
                    ChannelToolchain::install(dist_opts).await?.status
                }
                Err(e) => Err(e)?,
            };

            writeln!(cfg.process.stdout().lock())?;
            common::show_channel_update(cfg, PackageUpdate::Toolchain(desc.clone()), Ok(status))?;
        }
    } else if ensure_active_toolchain {
        let (toolchain, source) = cfg.ensure_active_toolchain(force_non_host, true).await?;
        info!("the active toolchain `{}` has been installed", *toolchain);
        info!("it's active because: {}", source.to_reason());
    } else {
        exit_code &= common::update_all_channels(cfg, opts.force, opts.check).await?;

        info!("cleaning up downloads & tmp directories");
        utils::delete_dir_contents_following_links(&cfg.download_dir);
        DownloadCfg::new(cfg).tmp_cx.clean();
    }

    Ok(exit_code)
}

fn split_run_args(cfg: &Cfg<'_>, args: &[String]) -> anyhow::Result<Vec<String>> {
    let Some((first, rest)) = args.split_first() else {
        bail!("rustover run requires a command");
    };

    // A channel, an installed custom toolchain, a leading +name, or an
    // absolute toolchain directory is the +toolchain argument. An uninstalled
    // custom name is the program, so `rustover run cargo build` resolves from
    // rust-toolchain.toml.
    if let Some(name) = toolchain_argument_name(cfg, first) {
        let command = if rest.is_empty() {
            "<command>".to_string()
        } else {
            rest.join(" ")
        };
        bail!(
            "the toolchain is a +toolchain argument before the subcommand\n\
             help: rustover +{name} run {command}"
        );
    }

    Ok(args.to_vec())
}

/// The toolchain name to place before `run`, when `first` is that name.
fn toolchain_argument_name(cfg: &Cfg<'_>, first: &str) -> Option<String> {
    if let Some(name) = first.strip_prefix('+')
        && !name.is_empty()
    {
        let shown = PartialToolchainNameOrPath::from_str(name)
            .map(|parsed| parsed.to_string())
            .unwrap_or_else(|_| name.to_string());
        return Some(shown);
    }

    if let Ok(parsed) = PartialToolchainName::from_str(first) {
        let reject = match &parsed {
            PartialToolchainName::Channel(_) => true,
            PartialToolchainName::Custom(custom) => ToolchainNameOrPath::from(custom.clone())
                .path(cfg)
                .symlink_metadata()
                .is_ok(),
        };
        if reject {
            return Some(parsed.to_string());
        }
    }

    ToolchainPath::try_from(Path::new(first))
        .ok()
        .map(|path| path.to_string())
}

async fn run(cfg: &Cfg<'_>, args: Vec<String>) -> anyhow::Result<ExitStatus> {
    let command = split_run_args(cfg, &args)?;
    // A +toolchain argument installs a missing channel and skips components
    // that are not in the manifest. A rust-toolchain.toml file keeps its
    // component list and uses the normal install.
    let toolchain = if let Some(override_name) = cfg.toolchain_override.clone() {
        let name = override_name
            .resolve()
            .complete(&cfg.default_host_tuple()?)?;
        let EnsureInstalled {
            inner: toolchain,
            status,
        } = Toolchain::from_local(name, true, cfg).await?;
        EnsureInstalled::new(toolchain.name().clone(), status).warn_auto_install(cfg.process);
        toolchain
    } else {
        let (name, source) = cfg.ensure_active_toolchain(false, false).await?;
        name.warn_auto_install(cfg.process);
        Toolchain::with_source(cfg, name.inner, &source)?
    };
    let cmd = toolchain.command(&command[0])?;
    command::run_command_for_dir(cmd, &command[0], &command[1..])
}

async fn which(cfg: &Cfg<'_>, binary: &str) -> anyhow::Result<ExitCode> {
    let (toolchain, source) = cfg.local_toolchain(None).await?;

    let binary_path = toolchain.binary_file(binary);
    if utils::is_file(&binary_path) {
        writeln!(cfg.process.stdout().lock(), "{}", binary_path.display())?;
        return Ok(ExitCode::SUCCESS);
    }

    let toolchain_name = toolchain.name();
    let Some(component_name) = component_for_bin(binary) else {
        return Err(anyhow!(
            "unknown binary '{binary}' in toolchain '{toolchain_name}'",
        ));
    };

    // A `+toolchain` argument has to be repeated on the suggested command.
    // A rust-toolchain.toml file is already the active toolchain.
    let selector = match source {
        ActiveSource::CommandLine => format!("+{} ", toolchain.name()),
        ActiveSource::ToolchainFile(_) => String::new(),
    };

    Err(anyhow!(
        "'{binary}' is not installed for the toolchain '{toolchain_name}'.\nhelp: run `rustover {selector}component add {component_name}` to install it"
    ))
}

fn show(cfg: &Cfg<'_>) -> anyhow::Result<ExitCode> {
    let Some((name, _)) = cfg.active_toolchain()? else {
        return Err(no_toolchain_error(cfg.process));
    };
    writeln!(cfg.process.stdout().lock(), "{name}")?;
    Ok(ExitCode::SUCCESS)
}

#[tracing::instrument(level = "trace", skip_all)]
async fn show_active_toolchain(cfg: &Cfg<'_>, verbose: bool) -> anyhow::Result<ExitCode> {
    match cfg.maybe_ensure_active_toolchain(None).await? {
        Some((toolchain_name, source)) => {
            let toolchain = Toolchain::with_source(cfg, toolchain_name, &source)?;
            if verbose {
                writeln!(
                    cfg.process.stdout().lock(),
                    "{}\nactive because: {}\ncompiler: {}\npath: {}",
                    toolchain.name(),
                    source.to_reason(),
                    toolchain.rustc_version(),
                    toolchain.path().display()
                )?;
            } else {
                writeln!(
                    cfg.process.stdout().lock(),
                    "{} ({})",
                    toolchain.name(),
                    source.to_reason()
                )?;
            }
        }
        None => return Err(anyhow!("no active toolchain")),
    }
    Ok(ExitCode::SUCCESS)
}

#[tracing::instrument(level = "trace", skip_all)]
fn show_rustover_home(cfg: &Cfg<'_>) -> anyhow::Result<ExitCode> {
    writeln!(cfg.process.stdout().lock(), "{}", cfg.rustover_dir.display())?;
    Ok(ExitCode::SUCCESS)
}

async fn target_list(cfg: &Cfg<'_>, installed_only: bool, quiet: bool) -> anyhow::Result<ExitCode> {
    // If a toolchain is Distributable, we can assume it has a manifest and thus print all possible targets and the installed ones.
    // However, if it is a custom toolchain, we can only print the installed targets.
    // NB: this decision is made based on the absence of a manifest in custom toolchains.
    if let Ok(distributable) = ChannelToolchain::from_partial(None, cfg).await {
        common::list_items(
            distributable.components()?.into_iter().filter_map(|c| {
                if c.component.short_name() == "rust-std" && c.available {
                    c.component.target.map(|target| (target, c.installed))
                } else {
                    None
                }
            }),
            installed_only,
            quiet,
            cfg.process,
        )
    } else {
        let toolchain = cfg.toolchain_from_partial(None).await?.0;
        common::list_items(
            toolchain.installed_targets()?.iter().map(|s| (s, true)),
            installed_only,
            quiet,
            cfg.process,
        )
    }
}

async fn target_add(cfg: &Cfg<'_>, targets: Vec<String>) -> anyhow::Result<ExitCode> {
    // XXX: long term move this error to cli ? the normal .into doesn't work
    // because Result here is the wrong sort and expression type ascription
    // isn't a feature yet.
    // list_components *and* add_components would both be inappropriate for
    // custom toolchains.
    let distributable = ChannelToolchain::from_partial(None, cfg).await?;

    let all = targets.iter().any(|it| it == "all");
    if all && targets.len() != 1 {
        return Err(anyhow!(
            "`rustover target add {}` includes `all`",
            targets.join(" ")
        ));
    }

    if all {
        distributable
            .add_components(distributable.components()?.into_iter().filter_map(|c| {
                (c.available && !c.installed && c.component.short_name() == "rust-std")
                    .then_some(Ok(c.component))
            }))
            .await?;

        return Ok(ExitCode::SUCCESS);
    }

    distributable
        .add_components(
            targets
                .into_iter()
                .map(|target| Ok(Component::std(TargetTuple::new(target)))),
        )
        .await?;

    Ok(ExitCode::SUCCESS)
}

async fn target_remove(cfg: &Cfg<'_>, targets: Vec<TargetTuple>) -> anyhow::Result<ExitCode> {
    let distributable = ChannelToolchain::from_partial(None, cfg).await?;

    if targets.contains(&cfg.default_host_tuple()?) {
        warn!(
            "removing the default host target; proc-macros and build scripts might no longer build"
        );
    }

    let mut remaining_targets = distributable.toolchain.installed_targets()?;
    remaining_targets.retain(|it| !targets.contains(it));
    if remaining_targets.is_empty() {
        warn!("removing the last target; no build targets will be available");
    }

    distributable
        .remove_components(targets.into_iter().map(|c| Ok(Component::std(c))))
        .await?;
    Ok(ExitCode::SUCCESS)
}

async fn component_list(
    cfg: &Cfg<'_>,
    installed_only: bool,
    quiet: bool,
) -> anyhow::Result<ExitCode> {
    // downcasting required because the toolchain files can name any toolchain
    if let Ok(distributable) = ChannelToolchain::from_partial(None, cfg).await {
        common::list_items(
            distributable
                .components()?
                .into_iter()
                .filter_map(|c| c.available.then_some((c.name, c.installed))),
            installed_only,
            quiet,
            cfg.process,
        )
    } else {
        let toolchain = cfg.toolchain_from_partial(None).await?.0;
        common::list_items(
            toolchain
                .installed_components()?
                .iter()
                .map(|s| (s.name(), true)),
            installed_only,
            quiet,
            cfg.process,
        )
    }
}

async fn component_add(
    cfg: &Cfg<'_>,
    components: Vec<String>,
    target: Option<String>,
) -> anyhow::Result<ExitCode> {
    let distributable = ChannelToolchain::from_partial(None, cfg).await?;

    let target = get_target(target, &distributable);

    distributable
        .add_components(
            components
                .into_iter()
                .map(|component| Component::try_new(&component, &distributable, target.as_ref())),
        )
        .await?;

    Ok(ExitCode::SUCCESS)
}

fn get_target(target: Option<String>, distributable: &ChannelToolchain<'_>) -> Option<TargetTuple> {
    target
        .map(TargetTuple::new)
        .or_else(|| Some(distributable.desc().target.clone()))
}

async fn component_remove(
    cfg: &Cfg<'_>,
    components: Vec<String>,
    target: Option<String>,
) -> anyhow::Result<ExitCode> {
    let distributable = ChannelToolchain::from_partial(None, cfg).await?;
    let target = get_target(target, &distributable);

    distributable
        .remove_components(
            components
                .iter()
                .map(|component| Component::try_new(component, &distributable, target.as_ref())),
        )
        .await?;
    Ok(ExitCode::SUCCESS)
}

async fn toolchain_link(
    cfg: &Cfg<'_>,
    toolchain: &CustomToolchainName,
    src: &Path,
) -> anyhow::Result<ExitCode> {
    cfg.ensure_toolchains_dir()?;
    let mut pathbuf = PathBuf::from(src);

    pathbuf.push("lib");
    utils::assert_is_directory(&pathbuf)?;
    pathbuf.pop();
    pathbuf.push("bin");
    utils::assert_is_directory(&pathbuf)?;
    pathbuf.push(format!("rustc{EXE_SUFFIX}"));
    utils::assert_is_file(&pathbuf)?;

    InstallMethod::Link {
        src: &cfg.current_dir.join(src),
        toolchain,
        cfg,
    }
    .install(None)
    .await?;

    Ok(ExitCode::SUCCESS)
}

fn toolchain_unlink(cfg: &Cfg<'_>, toolchain: &CustomToolchainName) -> anyhow::Result<ExitCode> {
    let path = ToolchainNameOrPath::from(toolchain.clone()).path(cfg);
    let metadata = fs::symlink_metadata(&path)
        .with_context(|| format!("no linked toolchain named '{toolchain}'"))?;
    if !metadata.file_type().is_symlink() {
        bail!("'{toolchain}' is not a linked custom toolchain");
    }
    utils::remove_dir("toolchain link", &path)?;
    info!("unlinked toolchain {toolchain}");
    Ok(ExitCode::SUCCESS)
}

async fn toolchain_remove(cfg: &Cfg<'_>, opts: UninstallOpts) -> anyhow::Result<ExitCode> {
    let active_toolchain = cfg
        .maybe_ensure_active_toolchain(Some(false))
        .await
        .ok()
        .flatten()
        .map(|(it, _)| it);

    for toolchain_name in opts.toolchain {
        let toolchain_name = toolchain_name.complete(&cfg.default_host_tuple()?)?;

        if active_toolchain
            .as_ref()
            .is_some_and(|n| n == &toolchain_name)
        {
            warn!(
                "removing the active toolchain; a toolchain will be required for running Rust tools"
            );
        }

        Toolchain::ensure_removed(cfg, toolchain_name.into())?;
    }
    Ok(ExitCode::SUCCESS)
}

fn pin_active_toolchain(qualified: bool, cfg: &Cfg<'_>) -> anyhow::Result<ExitCode> {
    let default_host = cfg.default_host_tuple()?;

    let Some((mut r#override, _)) = cfg.find_override_config()? else {
        anyhow::bail!("no toolchain is selected to pin");
    };
    if qualified {
        r#override.qualify(&default_host);
    }

    let r#override = OverrideFile::from_override(r#override)?;

    let rel_path = "rust-toolchain.toml";
    let path = cfg.process.current_dir()?.join(rel_path);
    if path
        .try_exists()
        .context("failed to check for existing override file")?
    {
        return Err(anyhow!(
            "found existing override file at '{rel_path}', refusing to overwrite"
        ));
    }

    let mut toml_buf = toml::ser::Buffer::new();
    r#override
        .serialize(toml::Serializer::new(&mut toml_buf))
        .context("failed to serialize override file to TOML")?;
    utils::write_file(
        "override file",
        &path,
        &format!(
            "# rust-toolchain.toml. The channel key is required.\n# The file layout is in doc/user-guide/src/overrides.md.\n\n{toml_buf}",
        ),
    )?;
    Ok(ExitCode::SUCCESS)
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum CompletionCommand {
    Rustover,
    Cargo,
}

impl ValueEnum for CompletionCommand {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Rustover, Self::Cargo]
    }

    fn to_possible_value<'a>(&self) -> Option<PossibleValue> {
        Some(match self {
            Self::Rustover => PossibleValue::new("rustover"),
            Self::Cargo => PossibleValue::new("cargo"),
        })
    }
}

impl fmt::Display for CompletionCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.to_possible_value() {
            Some(v) => write!(f, "{}", v.get_name()),
            None => unreachable!(),
        }
    }
}

fn output_completion_script(
    shell: Shell,
    command: CompletionCommand,
    process: &Process,
) -> anyhow::Result<ExitCode> {
    match command {
        CompletionCommand::Rustover => {
            clap_complete::generate(
                shell,
                &mut Rustover::command(),
                "rustover",
                &mut process.stdout().lock(),
            );
        }
        CompletionCommand::Cargo => {
            if let Shell::Zsh = shell {
                writeln!(process.stdout().lock(), "#compdef cargo")?;
            }

            let script = match shell {
                Shell::Bash => "/etc/bash_completion.d/cargo",
                Shell::Zsh => "/share/zsh/site-functions/_cargo",
                _ => {
                    return Err(anyhow!(
                        "{command} does not currently support completions for {shell}"
                    ));
                }
            };

            writeln!(
                process.stdout().lock(),
                "if command -v rustc >/dev/null 2>&1; then\n\
                    \tsource \"$(rustc --print sysroot)\"{script}\n\
                 fi",
            )?;
        }
    }

    Ok(ExitCode::SUCCESS)
}

async fn display_version(cfg: &mut Cfg<'_>) -> anyhow::Result<()> {
    info!("this is the version for the rustover toolchain manager, not the rustc compiler");
    cfg.toolchain_override = cfg
        .process
        .args()
        .find_map(|arg| {
            arg.strip_prefix('+')
                .map(Override::<PartialToolchainNameOrPath>::from_str)
        })
        .transpose()?;

    match cfg.maybe_ensure_active_toolchain(None).await {
        Ok(Some((name, _))) => match Toolchain::new(cfg, name) {
            Ok(tc) => info!(
                "the currently active `rustc` version is `{}`",
                tc.rustc_version()
            ),
            Err(RustoverError::ToolchainNotInstalled {
                name,
                is_active: true,
            }) => {
                info!("the active toolchain `{name}` is not installed");
            }
            Err(err) => report_error(
                &anyhow!(err).context("failed to display the current `rustc` version"),
                cfg.process,
            ),
        },
        Ok(None) => info!("no `rustc` is currently active"),
        Err(err) => report_error(
            &err.context("failed to display the current `rustc` version"),
            cfg.process,
        ),
    }

    Ok(())
}
