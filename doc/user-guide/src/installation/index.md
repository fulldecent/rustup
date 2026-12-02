# Installation

`rustover-init` copies the `rustover` binary to `$HOME/.cargo/bin/rustover` on
Unix and to `%USERPROFILE%\.cargo\bin\rustover.exe` on Windows. The installer
leaves `PATH` unchanged and does not download a toolchain.

Invoke that executable, install a toolchain, and name it:

```console
rustover toolchain install stable
```

```toml
[toolchain]
channel = "stable"
```

A command also accepts an in-line toolchain, such as
`rustover +stable run cargo build`. Remove the install with
`rustover self uninstall`.

Other ways to obtain the binary are in [other installation methods].

[other installation methods]: other.md

## Choosing where to install

`rustover` allows you to customise your installation by setting the environment
variables `CARGO_HOME` and `RUSTOVER_HOME` before running the `rustover-init`
executable. As mentioned in the [Environment Variables] section, `RUSTOVER_HOME`
sets the root `rustover` folder, which is used for storing installed toolchains
and configuration options. `CARGO_HOME` contains cache files used by [cargo].

Keep these environment variables set for later `rustover` commands. The
installer does not add `CARGO_HOME/bin` to `PATH`.

[Environment Variables]: ../environment-variables.md
[cargo]: https://doc.rust-lang.org/cargo/

## Installing nightly

`rustover-init` does not download a toolchain. Install the channel you want
afterwards. To install `nightly` along with `clippy` or `miri`, and allow
rustover to downgrade until those [components] exist:

```console
rustover toolchain install nightly --allow-downgrade --profile minimal --component clippy
```

This can be used in CI to get a toolchain which meets your criteria.

[components]: ../concepts/components.md

## Enable tab completion for Bash, Fish, Zsh, or PowerShell

`rustover` now supports generating completion scripts for Bash, Fish, Zsh, and
PowerShell. See `rustover help completions` for full details, but the gist is as
simple as using one of the following:

```console
# Bash
$ rustover completions bash > ~/.local/share/bash-completion/completions/rustover

# Bash (macOS/Homebrew)
$ rustover completions bash > $(brew --prefix)/etc/bash_completion.d/rustover.bash-completion

# Fish
$ mkdir -p ~/.config/fish/completions
$ rustover completions fish > ~/.config/fish/completions/rustover.fish

# Zsh
$ rustover completions zsh > ~/.zfunc/_rustover

# PowerShell v5.0+
$ rustover completions powershell >> $PROFILE.CurrentUserCurrentHost
# or
$ rustover completions powershell | Out-String | Invoke-Expression
```

**Note**: you may need to restart your shell in order for the changes to take
effect.

For `zsh`, you must then add the following line in your `~/.zshrc` before
`compinit`:

```zsh
fpath+=~/.zfunc
```

In Xonsh you can reuse Fish completion by installing [xontrib-fish-completer](https://github.com/xonsh/xontrib-fish-completer).
