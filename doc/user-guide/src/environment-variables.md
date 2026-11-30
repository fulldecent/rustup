# Environment variables

- `RUSTOVER_LOG` (default: none). Enables Rustover's "custom logging mode". In this mode,
  the verbosity of Rustover's log lines can be specified with `tracing_subscriber`'s
  [directive syntax]. For example, set `RUSTOVER_LOG=rustover=DEBUG` to receive log lines
  from `rustover` itself with a maximal verbosity of `DEBUG`.

- `RUSTOVER_HOME` (default: `~/.rustover` or `%USERPROFILE%/.rustover`). Sets the
  root `rustover` folder, used for storing installed toolchains and
  configuration options.

- `RUSTOVER_DIST_SERVER` (default: `https://static.rust-lang.org`). Sets the root
  URL for downloading static resources related to Rust. You can change this to
  instead use a local mirror, or to test the binaries from the staging
  directory.

- ~~`RUSTOVER_DIST_ROOT`~~ _deprecated_ (default: `https://static.rust-lang.org/dist`).
  Use `RUSTOVER_DIST_SERVER` instead.

- `RUSTOVER_UPDATE_ROOT` (default `https://static.rust-lang.org/rustup`). Sets
  the root URL `rustover-init.sh` uses when downloading the rustover binary.
  The installed `rustover` command does not read this variable.

- `RUSTOVER_VERSION` (default: none). Overrides the rustover version (e.g. `1.27.1`)
  `rustover-init.sh` downloads. The installed `rustover` command does not read this variable.

- `RUSTOVER_IO_THREADS` _unstable_ (default: reported cpu count, max 8). Sets the
  number of threads to perform close IO in. Set to `1` to force
  single-threaded IO for troubleshooting, or an arbitrary number to override
  automatic detection.

- `RUSTOVER_TERM_COLOR` (default: `auto`). Controls whether colored output is used in the terminal.
  Set to `auto` to use colors only in tty streams, to `always` to always enable colors,
  or to `never` to disable colors.

- `RUSTOVER_UNPACK_RAM` _unstable_ (default: free memory or 500MiB if unable to tell, min 210MiB). Caps the amount of
  RAM (in bytes) `rustover` will use for IO tasks while unpacking.

- `RUSTOVER_NO_BACKTRACE`. Disables backtraces on non-panic errors even when
  `RUST_BACKTRACE` is set.

- `RUSTOVER_PERMIT_COPY_RENAME` _unstable_. When set, allows rustover to fall-back
  to copying files if attempts to `rename` result in cross-device link
  errors. These errors occur on OverlayFS, which is used by [Docker][dc]. This
  feature sacrifices some transactions protections and may be removed at any
  point. Linux only.

- `RUSTOVER_AUTO_INSTALL` (default: 1) When set to `1`, installs the active
  toolchain when it is absent. Set this value to `0` to disable automatic
  installation.

- `RUSTOVER_TERM_PROGRESS_WHEN` (default: `auto`). Controls whether download status lines are shown.
  Set to `always` to always print them, and to `never` to hide them.

- `RUSTOVER_DOWNLOAD_TIMEOUT` _unstable_ (default: 180). Allows to override the default
  timeout (in seconds) for downloading components.

- `RUSTOVER_CONCURRENT_DOWNLOADS` _unstable_ (default: 2). Controls the number of
  downloads made concurrently.

- `RUSTOVER_TOOLCHAIN_SOURCE` _unstable_. Set by rustover to tell the child how the toolchain was selected (`cli` or `toolchain-file`). Non-rustover tools should not set this environment variable.

[directive syntax]: https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html#directives
[dc]: https://docs.docker.com/storage/storagedriver/overlayfs-driver/#modifying-files-or-directories
