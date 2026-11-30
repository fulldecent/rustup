//! The big installation messages. These are macros because the first
//! argument of format! needs to be a literal.

macro_rules! pre_install_msg {
    () => {
        r"
# Welcome to Rust!

This copies the rustover binary into place and records install metadata.

Rustover metadata will be installed into the rustover home directory,
located at:

    {rustover_home}

This can be modified with the `RUSTOVER_HOME` environment variable.

The cargo home directory is located at:

    {cargo_home}

This can be modified with the `CARGO_HOME` environment variable.

The rustover binary will be copied to:

    {rustover_bin}

Invoke that executable. Install a toolchain afterwards with
`rustover toolchain install`, then name it in `rust-toolchain.toml`
or pass a `+toolchain` argument.

You can uninstall at any time with `rustover self uninstall`.
"
    };
}

macro_rules! post_install_msg {
    () => {
        r"# rustover is installed

The rustover binary is at `{rustover_bin}`.

Install a toolchain with `rustover toolchain install`, then name it
in `rust-toolchain.toml` or pass a `+toolchain` argument.
"
    };
}

macro_rules! pre_uninstall_msg {
    () => {
        r"# Thanks for hacking in Rust!

This will uninstall all Rust toolchains and data, and remove
the rustover binary.

"
    };
}
