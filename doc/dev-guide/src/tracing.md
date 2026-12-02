# Tracing

Similar to other tools in the Rust ecosystem like rustc and cargo,
rustover also provides observability/logging features via the `tracing` crate.

The verbosity of logs is controlled via the `RUSTOVER_LOG` environment
variable using `tracing_subscriber`'s [directive syntax].

[directive syntax]: https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html#directives

## Console-based tracing

A `tracing_subscriber` that prints log lines directly to `stderr` is directly
available in the prebuilt version of rustover since v1.28.0.

For historical reasons, if `RUSTOVER_LOG` is not set, this subscriber will print
the log lines in a format that mimics the "legacy" `stderr` output in older
versions of rustover:

```console
> rustover toolchain install stable
info: using existing install for stable-aarch64-apple-darwin

  stable-aarch64-apple-darwin unchanged - rustc 1.79.0 (129f3b996 2024-06-10)
```

However, once `RUSTOVER_LOG` is set to any value, rustover's "custom logging mode" will
be activated, and `tracing_subscriber`'s builtin output format will be used instead:

```console
> RUSTOVER_LOG=trace rustover toolchain install stable
2024-06-16T12:08:48.732894Z  INFO rustover::cli::common: using existing install for stable-aarch64-apple-darwin

  stable-aarch64-apple-darwin unchanged - rustc 1.79.0 (129f3b996 2024-06-10)
```

Please note that since `RUSTOVER_LOG=trace` essentially accepts log lines from
all possible sources, you might sometimes see log lines coming from rustover's
dependencies, such as `hyper_util` in the following example:

```console
> RUSTOVER_LOG=trace rustover update
[..]
2024-06-16T12:12:45.569428Z TRACE hyper_util::client::legacy::client: http1 handshake complete, spawning background dispatcher task
2024-06-16T12:12:45.648682Z TRACE hyper_util::client::legacy::pool: pool dropped, dropping pooled (("https", static.rust-lang.org))

   stable-aarch64-apple-darwin unchanged - rustc 1.79.0 (129f3b996 2024-06-10)
  nightly-aarch64-apple-darwin unchanged - rustc 1.81.0-nightly (3cf924b93 2024-06-15)

2024-06-16T12:12:45.693350Z  INFO rustover::cli::rustover_mode: cleaning up downloads & tmp directories
```

It is also possible to limit the sources of the log lines and the desired
max level for each source. For example, set `RUSTOVER_LOG=rustover=DEBUG` to
receive log lines only from `rustover` itself with a max verbosity of `DEBUG`.

## Adding instrumentation

Instrumenting a currently uninstrumented function is mostly simply done like so:

```rust
#[tracing::instrument(level = "trace", err(level = "trace"), skip_all)]
```

`skip_all` is not required, but some core structs don't implement `Debug` yet, and
others have a lot of output in `Debug`: tracing adds some overheads, so keeping
spans lightweight can help avoid frequency bias in the results - where
parameters with large debug in frequently called functions show up as much
slower than they are.

Some good general heuristics:

- Do instrument slow blocking functions
- Do instrument functions with many callers or that call many different things,
  as these tend to help figure the puzzle of what-is-happening
- Default to not instrumenting thin shim functions (or at least, only instrument
  them temporarily while figuring out the shape of a problem)
- Be wary of debug build timing - release optimisations make a huge difference,
  though debug is a lot faster to iterate on. If something isn't a problem in
  release don't pay it too much heed in debug.
