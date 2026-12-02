/// The CLI specific code lives in the cli module and sub-modules.
#[macro_use]
pub mod log;
pub mod common;
mod completions;
pub mod errors;
mod help;
mod job;
mod markdown;
mod style;
pub mod proxy_mode;
pub mod rustover_mode;
pub mod self_update;
pub mod setup_mode;
