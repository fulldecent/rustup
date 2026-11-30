use std::fmt;

use anstyle::{AnsiColor, Color, Style};
use tracing::{Event, Subscriber, level_filters::LevelFilter};
use tracing_subscriber::{
    EnvFilter, Layer, Registry,
    fmt::{
        FmtContext,
        format::{self, FormatEvent, FormatFields},
    },
    layer::SubscriberExt,
    registry::LookupSpan,
    reload,
};

use crate::{process::Process, utils::notify::NotificationLevel};

pub fn tracing_subscriber(
    process: &Process,
) -> (impl Subscriber + use<>, reload::Handle<EnvFilter, Registry>) {
    let (console_logger, console_filter) = console_logger(process);
    (Registry::default().with(console_logger), console_filter)
}

/// A [`tracing::Subscriber`] [`Layer`][`tracing_subscriber::Layer`] that prints out the log
/// lines to the current [`Process`]' `stderr`.
///
/// When the `RUSTOVER_LOG` environment variable is present, a standard [`tracing_subscriber`]
/// formatter will be used according to the filtering directives set in its value.
/// Otherwise, this logger will use [`EventFormatter`] to mimic "classic" Rustover `stderr` output.
fn console_logger<S>(process: &Process) -> (impl Layer<S> + use<S>, reload::Handle<EnvFilter, S>)
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    let maybe_rustover_log_directives = process.var("RUSTOVER_LOG");
    let process = process.clone();
    let logger = tracing_subscriber::fmt::layer()
        .with_writer(process.stderr())
        .with_ansi(true)
        .with_ansi_sanitization(false); // `process.stderr()` will translate ANSI escape codes
    if let Ok(directives) = maybe_rustover_log_directives {
        let (env_filter, handle) = reload::Layer::new(
            EnvFilter::builder()
                .with_default_directive(LevelFilter::INFO.into())
                .parse_lossy(directives),
        );
        (logger.compact().with_filter(env_filter).boxed(), handle)
    } else {
        // Receive log lines from Rustover only.
        let (env_filter, handle) = reload::Layer::new(EnvFilter::new("rustover=INFO"));
        (
            logger
                .event_format(EventFormatter)
                .with_filter(env_filter)
                .boxed(),
            handle,
        )
    }
}

// Adapted from
// https://docs.rs/tracing-subscriber/latest/tracing_subscriber/fmt/trait.FormatEvent.html#examples
struct EventFormatter;

impl<S, N> FormatEvent<S, N> for EventFormatter
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: format::Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let level = NotificationLevel::from(*event.metadata().level());
        {
            let level_style = Style::new().bold().fg_color(level.fg_color());
            write!(&mut writer, "{level_style}{level}:{level_style:#} ")?;
        }
        ctx.field_format().format_fields(writer.by_ref(), event)?;
        writeln!(writer)
    }
}

impl NotificationLevel {
    fn fg_color(&self) -> Option<Color> {
        match self {
            Self::Trace => Some(AnsiColor::Blue.into()),
            Self::Debug => Some(AnsiColor::Magenta.into()),
            Self::Info => None,
            Self::Warn => Some(AnsiColor::Yellow.into()),
            Self::Error => Some(AnsiColor::Red.into()),
        }
    }
}
