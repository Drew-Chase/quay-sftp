# Packaging

`just package` builds every package this system can make into `dist/`, named
`quay-sftp-v<version>-<system>-<processor><ending>`. The version comes from `app/Cargo.toml`. Every package carries
`LICENSE`, the OFL texts of the bundled fonts and `licenses/THIRD-PARTY-LICENSES.txt`. The AppImage adds the license of
the `libxkbcommon-x11` it bundles.

## Library licenses

`just licenses` writes `licenses/THIRD-PARTY-LICENSES.txt` with `cargo-about` 0.9.3
(`cargo install cargo-about --version 0.9.3 --locked`), for all six platforms at once. It then adds notices that
`cargo-about` skips, such as the ones for borrowed code and icons. The release fails when the file is out of date, so
run it after every dependency change, Dependabot's included. A license that isn't in `licenses/about.toml` also fails.

## installer.sh

- It installs to `~/.local/lib/quay-sftp` with a link in `~/.local/bin`. The user owns that folder, so the app can
  update itself there. The app's data is in `~/.local/share/quay` and is never touched.
- The icon and desktop file are inside the script, so it works when piped from `curl`. A test compares them with the
  originals.
- The desktop file starts the program by its full path, because launchers often don't have `~/.local/bin` in their path.

| System | Recipes | Tools needed beyond Rust |
|---|---|---|
| Linux | `tarball`, `deb`, `rpm`, `appimage`, `flatpak` | cargo-deb, cargo-generate-rpm, appimagetool, flatpak-builder with the 25.08 runtime and SDK, and the libraries from `just linux-deps` |
| macOS | `dmg`, `macos-portable` | the command line tools (`codesign`, `hdiutil`, `ditto`) |
| Windows | `nsis`, `msi`, `windows-portable` | NSIS, WiX 5.0.2 (`dotnet tool install --global wix --version 5.0.2`), LLVM on ARM64 |

`APPIMAGETOOL` and `APPIMAGE_RUNTIME` point at a particular appimagetool and AppImage runtime.
Set `APPIMAGE_EXTRACT_AND_RUN=1` where FUSE is missing.

## Releases

The app updates itself from these releases, so the package names, `SHA256SUMS.txt` and the setup program's `/UPDATE`
option have to stay as they are. `crates/update/README.md` says how each package updates.

Pushing a tag `vX.Y.Z` runs `.github/workflows/release.yml`, which publishes a GitHub release with an empty changelog
and every package plus `SHA256SUMS.txt`. A version with a hyphen becomes a prerelease. Running the workflow by hand
uploads the packages to the run and creates no release. `just publish <version>` makes the tag.

The release also runs the checks in `.github/workflows/ci.yml`, and nothing is published when one fails. They don't run
on ordinary commits or pull requests, so run `just ci` before tagging, or start the CI workflow by hand.

## Choices

- WiX 5.0.2 builds both x64 and ARM64 and predates the maintenance fee that later versions ask for.
- The NSIS installer is per user and needs no administrator rights. The MSI installs for the whole machine.
- `dnf` installs the `.rpm`; there is no separate package for it.
- The Linux programs are built on Ubuntu 22.04, so they need glibc 2.35 or newer.
- The program looks for libraries in `../lib` beside it. The AppImage puts `libxkbcommon-x11` there,
  since not every desktop has them.
- The Flatpak packages the built program rather than compiling from source, and can reach the home folder, which the local files panel needs.
- The macOS app is signed ad hoc and not notarized, and no Windows file is signed, so both systems warn on first start.
- MSI and macOS versions drop a prerelease suffix, because neither accepts one.
- The icons are drawn from `.design/assets/logo/app-icon.svg` with `resvg`.

The application id is `io.github.drew_chase.Quay`. The app sets it on its windows so desktops match them to the
launcher. The macOS bundle id is `io.github.drew-chase.Quay`, because bundle ids can't hold underscores.
