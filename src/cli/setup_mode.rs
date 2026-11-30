use std::path::PathBuf;

use anyhow::format_err;
use clap::Parser;
use tracing::warn;
use tracing_subscriber::{EnvFilter, Registry, reload::Handle};

use crate::{
    cli::{
        common::{self, update_console_filter},
        self_update::InstallOpts,
    },
    dist::Profile,
    process::Process,
    utils,
};

/// The installer for rustover
#[derive(Debug, Parser)]
#[command(
    name = "rustover-init",
    bin_name = "rustover-init[EXE]",
    version = common::version(),
    before_help = format!("rustover-init {}", common::version()),
    styles = super::style::CLAP_STYLING
)]
struct RustoverInit {
    /// Set log level to 'DEBUG' if 'RUSTOVER_LOG' is unset
    #[arg(short, long, conflicts_with = "quiet")]
    verbose: bool,

    /// Disable progress output, set log level to 'WARN' if 'RUSTOVER_LOG' is unset
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,

    /// Disable confirmation prompt
    #[arg(short = 'y', long = "yes")]
    no_prompt: bool,

    /// Choose a default host tuple
    #[arg(long)]
    default_host: Option<String>,

    #[arg(long, value_enum, default_value_t)]
    profile: Profile,

    /// Internal testament dump used during CI. Not for users
    #[arg(long, hide = true)]
    dump_testament: bool,
}

#[tracing::instrument(level = "trace", skip(process, console_filter))]
pub async fn main(
    current_dir: PathBuf,
    process: &Process,
    console_filter: Handle<EnvFilter, Registry>,
) -> anyhow::Result<utils::ExitCode> {
    use clap::error::ErrorKind;

    let RustoverInit {
        verbose,
        quiet,
        no_prompt,
        default_host,
        profile,
        dump_testament,
    } = match RustoverInit::try_parse() {
        Ok(args) => args,
        Err(e) if [ErrorKind::DisplayHelp, ErrorKind::DisplayVersion].contains(&e.kind()) => {
            use std::io::Write as _;
            write!(process.stdout().lock(), "{}", e.render().ansi())?;
            return Ok(utils::ExitCode::SUCCESS);
        }
        Err(e) => return Err(format_err!("{}", e.render().ansi())),
    };

    if dump_testament {
        return common::dump_testament(process);
    }

    if profile == Profile::Complete {
        warn!("{}", common::WARN_COMPLETE_PROFILE);
    }

    update_console_filter(process, &console_filter, quiet, verbose);

    let opts = InstallOpts {
        default_host_tuple: default_host,
        profile,
    };
    opts.install(current_dir, no_prompt, quiet, process).await
}
