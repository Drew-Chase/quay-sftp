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

## Previews

Open a file to see it. Pictures (PNG, JPEG, WebP, GIF, SVG and more), PDFs, Markdown and HTML are shown as previews, and
other text files open in the editor. `Ctrl+Shift+V` switches Markdown, HTML and SVG between the preview and the source.
HTML is shown as a formatted article: no scripts run, and nothing is loaded from the web.

## Keyboard

| Keys | What they do |
|---|---|
| `F6`, `Shift+F6` | Next or previous panel |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next or previous tab in the panel |
| `Tab`, `Shift+Tab` | Next or previous control |
| Arrows, `Enter` | Move in a list, open |
| `Space`, `Ctrl+Up`, `Ctrl+Down` | Select a file, move without selecting |
| Letters | Jump to a name that begins with them |
| `Shift+F10` | Menu for the selected file |
| `Ctrl+P` | Search every command |

The back and forward buttons of a mouse go through the folders you visited. Shortcuts can be seen in the settings.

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
