use std::io::{self, Write};

#[cfg(feature = "test")]
use anstream::StripStream;
use anstream::{AutoStream, ColorChoice};
use tracing_subscriber::fmt::MakeWriter;

use super::Process;
#[cfg(feature = "test")]
use super::file_source::TestWriter;

/// A colorable terminal that can be written to
pub struct ColorableTerminal {
    inner: TerminalInner,
    is_a_tty: bool,
    color_choice: ColorChoice,
}

impl ColorableTerminal {
    pub(super) fn stdout(process: &Process) -> Self {
        let is_a_tty = match process {
            Process::OsProcess(p) => p.stdout_is_a_tty,
            #[cfg(feature = "test")]
            Process::TestProcess(_) => unreachable!(),
        };

        Self::new(StreamSelector::Stdout, is_a_tty, process)
    }

    pub(super) fn stderr(process: &Process) -> Self {
        let is_a_tty = match process {
            Process::OsProcess(p) => p.stderr_is_a_tty,
            #[cfg(feature = "test")]
            Process::TestProcess(_) => unreachable!(),
        };

        Self::new(StreamSelector::Stderr, is_a_tty, process)
    }

    #[cfg(feature = "test")]
    pub(super) fn test(writer: TestWriter, process: &Process) -> Self {
        Self::new(StreamSelector::TestWriter(writer), false, process)
    }

    /// A terminal that supports colorisation of a stream.
    /// If `RUSTOVER_TERM_COLOR` is set to `always`, or if the stream is a tty and
    /// `RUSTOVER_TERM_COLOR` either unset or set to `auto`,
    /// then color commands will be sent to the stream.
    /// Otherwise color commands are discarded.
    fn new(stream: StreamSelector, is_a_tty: bool, process: &Process) -> Self {
        let choice = process.color_choice(is_a_tty);
        let inner = match stream {
            StreamSelector::Stdout => TerminalInner::Stdout(AutoStream::new(io::stdout(), choice)),
            StreamSelector::Stderr => TerminalInner::Stderr(AutoStream::new(io::stderr(), choice)),
            #[cfg(feature = "test")]
            StreamSelector::TestWriter(w) if choice == ColorChoice::Always => {
                TerminalInner::StyledTestWriter(w)
            }
            #[cfg(feature = "test")]
            StreamSelector::TestWriter(w) => TerminalInner::TestWriter(StripStream::new(w)),
        };
        Self {
            inner,
            is_a_tty,
            color_choice: choice,
        }
    }

    pub fn lock(&self) -> ColorableTerminalLocked {
        match &self.inner {
            TerminalInner::Stdout(s) => ColorableTerminalLocked::Stdout(AutoStream::new(
                s.as_inner().lock(),
                self.color_choice,
            )),
            TerminalInner::Stderr(s) => ColorableTerminalLocked::Stderr(AutoStream::new(
                s.as_inner().lock(),
                self.color_choice,
            )),
            #[cfg(feature = "test")]
            TerminalInner::StyledTestWriter(w) => {
                ColorableTerminalLocked::StyledTestWriter(Box::new(w.clone()))
            }
            #[cfg(feature = "test")]
            TerminalInner::TestWriter(w) => ColorableTerminalLocked::TestWriter(StripStream::new(
                Box::new(w.as_inner().clone()),
            )),
        }
    }

    pub fn is_a_tty(&self) -> bool {
        self.is_a_tty
    }

    pub fn color_choice(&self) -> ColorChoice {
        self.color_choice
    }
}

impl<'a> MakeWriter<'a> for ColorableTerminal {
    type Writer = ColorableTerminalLocked;

    fn make_writer(&self) -> Self::Writer {
        self.lock()
    }
}

impl std::fmt::Debug for ColorableTerminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ColorableTerminal {{ inner: ... }}")
    }
}

pub enum ColorableTerminalLocked {
    Stdout(AutoStream<io::StdoutLock<'static>>),
    Stderr(AutoStream<io::StderrLock<'static>>),
    #[cfg(feature = "test")]
    StyledTestWriter(Box<dyn Write>),
    #[cfg(feature = "test")]
    TestWriter(StripStream<Box<dyn Write>>),
}

impl ColorableTerminalLocked {
    fn as_write(&mut self) -> &mut dyn Write {
        match self {
            Self::Stdout(s) => s,
            Self::Stderr(s) => s,
            #[cfg(feature = "test")]
            Self::StyledTestWriter(w) => w,
            #[cfg(feature = "test")]
            Self::TestWriter(w) => w,
        }
    }
}

impl Write for ColorableTerminalLocked {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.as_write().write(buf)
    }

    fn write_vectored(&mut self, bufs: &[io::IoSlice<'_>]) -> io::Result<usize> {
        self.as_write().write_vectored(bufs)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.as_write().flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        self.as_write().write_all(buf)
    }

    fn write_fmt(&mut self, args: std::fmt::Arguments<'_>) -> io::Result<()> {
        self.as_write().write_fmt(args)
    }
}

/// Internal state for ColorableTerminal
enum TerminalInner {
    Stdout(AutoStream<io::Stdout>),
    Stderr(AutoStream<io::Stderr>),
    #[cfg(feature = "test")]
    StyledTestWriter(TestWriter),
    #[cfg(feature = "test")]
    TestWriter(StripStream<TestWriter>),
}

/// Select what stream to make a terminal on
pub(super) enum StreamSelector {
    Stdout,
    Stderr,
    #[cfg(feature = "test")]
    TestWriter(TestWriter),
}
