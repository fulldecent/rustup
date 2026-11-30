# Examples

| Command                                                    | Description                                                          |
| ---------------------------------------------------------- | -------------------------------------------------------------------- |
| `channel = "nightly"` in `rust-toolchain.toml`             | Use the latest nightly for this directory                            |
| `rustover set profile minimal`                               | Set the default [profile]                                            |
| `rustover target list`                                       | List all available [targets] for the active toolchain                |
| `rustover target add arm-linux-androideabi`                  | Install the Android target                                           |
| `rustover target remove arm-linux-androideabi`               | Remove the Android target                                            |
| `rustover +nightly run rustc foo.rs`                         | Run the nightly compiler. See [in-line]                              |
| `rustover +nightly run bash`                                 | Run a shell configured for the nightly compiler                      |
| `rustover toolchain install stable-msvc`                    | On Windows, install the MSVC toolchain instead of GNU                |
| `channel = "nightly-2015-04-01"` in `rust-toolchain.toml`  | For the current directory, use a nightly from a specific date        |
| `rustover toolchain link my-toolchain "C:\RustInstallation"` | Install a custom toolchain by symlinking an existing installation    |
| `rustover show`                                              | Show which toolchain will be used in the current directory           |
| `rustover toolchain uninstall nightly`                       | Uninstall a given toolchain                                          |
| `rustover toolchain help`                                    | Show the `help` page for a subcommand (like `toolchain`)             |

[profile]: concepts/profiles.md
[in-line]: overrides.md#toolchain-override-shorthand
[targets]: cross-compilation.md
