# Quay

A modern SFTP and FTP browser for Windows, macOS and Linux, in the spirit of WinSCP and FileZilla. It has a built-in
shell and code editor, and every panel can be docked where you want it. It is written in Rust and drawn with GPUI,
with no web view.

Quay is being rewritten from scratch and has no release yet.

## Installing

| System | Packages, each for x86-64 and ARM64 |
|---|---|
| Windows | `setup.exe` installer (NSIS), `setup.msi` installer (WiX), portable zip |
| macOS | `.dmg`, portable zip |
| Linux | AppImage, `.deb`, `.rpm`, Flatpak, portable `.tar.gz` |

None of them are signed yet, so Windows and macOS warn the first time you open the app.

On any Linux system, `installer.sh` installs the newest release for your user and needs no root access:

```sh
curl -fsSL https://raw.githubusercontent.com/Drew-Chase/quay-sftp/master/installer.sh | sh
```

Use `./installer.sh --file <path>` for a `.tar.gz` you already have, and `./installer.sh --uninstall` to remove the app.

## Building

You need Rust (the toolchain is pinned in `rust-toolchain.toml`) and [just](https://just.systems). Windows also needs
the MSVC C++ build tools. On Debian and Ubuntu, `just linux-deps` installs the system libraries.

```sh
just dev
```

`just` lists every command. `just testserver` starts local servers to try the app on, and `just dev-clean` runs the
app without touching your real settings or keychain. [packaging/README.md](packaging/README.md) covers the packages.

## License

[MIT](LICENSE). The bundled Inter and JetBrains Mono fonts use the SIL Open Font License.
