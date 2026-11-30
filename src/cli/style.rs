//! Terminal styles. These match the clap-cargo palette without that crate.
use anstyle::{AnsiColor, Effects, Style};

const BOLD: Effects = Effects::BOLD;

/// The `test` feature uses one color palette on every host, matching the
/// snapshots. A normal windows build keeps the windows palette.
const USE_WINDOWS_COLORS: bool = cfg!(windows) && !cfg!(feature = "test");

const BRIGHT_BLUE: Style = if USE_WINDOWS_COLORS {
    AnsiColor::BrightCyan.on_default()
} else {
    AnsiColor::BrightBlue.on_default()
};

pub(crate) const HEADER: Style = AnsiColor::BrightGreen.on_default().effects(BOLD);
const USAGE: Style = HEADER;
pub(crate) const LITERAL: Style = AnsiColor::BrightCyan.on_default().effects(BOLD);
pub(crate) const PLACEHOLDER: Style = AnsiColor::Cyan.on_default();
pub(crate) const ERROR: Style = AnsiColor::BrightRed.on_default().effects(BOLD);
pub(crate) const WARN: Style = if USE_WINDOWS_COLORS {
    AnsiColor::BrightYellow.on_default()
} else {
    AnsiColor::Yellow.on_default()
}
.effects(BOLD);
pub(crate) const GOOD: Style = AnsiColor::BrightGreen.on_default().effects(BOLD);
const VALID: Style = AnsiColor::BrightCyan.on_default().effects(BOLD);
const INVALID: Style = WARN;
pub(crate) const CONTEXT: Style = BRIGHT_BLUE.effects(BOLD);

pub(crate) const UPDATE_ADDED: Style = GOOD;
pub(crate) const UPDATE_UPGRADED: Style = GOOD;
pub(crate) const UPDATE_UNCHANGED: Style = Style::new().effects(BOLD);

pub(crate) const CLAP_STYLING: clap::builder::styling::Styles =
    clap::builder::styling::Styles::styled()
        .header(HEADER)
        .usage(USAGE)
        .literal(LITERAL)
        .placeholder(PLACEHOLDER)
        .error(ERROR)
        .valid(VALID)
        .invalid(INVALID);
