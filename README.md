# Tonal Freshen

Installers for Windows audio plugins that are uneventful, reliable and fully usable with a screen reader.

Tonal Freshen builds a genuine MSI from a short description of a product. It is made for plugins that come as VST3 and CLAP, with an editor of their own, presets, and a script for JAWS. [Tonal Alloy](https://github.com/Nick6489/TonalAlloy) is its first user.

## What it does

- Installs, upgrades, repairs and uninstalls with Windows Installer, for all users of a computer.
- Never replaces a file in use, never closes a program, and never leaves something for the next restart of Windows. It names the programs that are in the way and stops.
- Keeps the plugins and their editor at the same version. If one file cannot be replaced, everything goes back to the old version.
- Sets up JAWS scripts and VST3 presets for the signed-in user, without administrator rights. What the user has changed stays.
- Works with the keyboard alone. Tests check what NVDA speaks in every dialog.

It does not look for updates. [spec.md](spec.md) describes the whole plan, and [docs/design.md](docs/design.md) what is built, why, and what is open.

## Build an installer

You need [Rust](https://rustup.rs) with the C++ tools of Visual Studio, and [WiX](https://docs.firegiant.com/wix/) 7, which needs the .NET SDK:

```sh
dotnet tool install --global wix --version 7.0.1
cargo build --release
target/release/freshen-pack <folder with product.toml> <output folder>
```

By building, you accept the [license of WiX 7](https://docs.firegiant.com/wix/osmf/). It asks for a fee from those who earn money with it.

- [Describe a product](docs/product.md)
- [Use an installer](docs/install.md), also without windows

## License

MIT, see [LICENSE](LICENSE). Products keep their own licenses.
