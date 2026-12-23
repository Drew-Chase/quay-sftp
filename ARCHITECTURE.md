# Architecture

One Cargo workspace. Libraries never depend on the app, and only `app` and `crates/ui` know about GPUI.

| Path | Package | Owns |
|---|---|---|
| `app` | `quay-sftp` | The desktop app: windows, screens, dock wiring, commands |
| `crates/core` | `quay_core` | The `RemoteFs` trait, file entries, remote paths, errors, connection profiles |
| `crates/sftp` | `quay_sftp` | SSH sign-in, host keys, SFTP and the shell channel |
| `crates/ftp` | `quay_ftp` | FTP and FTPS |
| `crates/transfer` | `quay_transfer` | The transfer queue: progress, cancel, resume, conflicts |
| `crates/terminal` | `quay_terminal` | Terminal state and key encoding, without drawing |
| `crates/storage` | `quay_storage` | Settings, saved connections, bookmarks, layouts, secrets |
| `crates/update` | `quay_update` | Finding new releases on GitHub and installing them |
| `crates/ui` | `quay_ui` | Theme, fonts, icons, controls, dock appearance |
| `tools/packager` | `packager` | Icons, installers, checksums, library licenses |
| `tools/testserver` | `testserver` | Local SFTP and FTP servers for development and tests |

## Inside the app

- `app/src/services.rs` holds the Tokio runtime and storage. `state` holds what every screen shares: connections,
  settings and updates.
- A `Session` (`session.rs`) is one open server: its browsing connection, its transfer queue and whether it was lost.
  It looks for a lost connection every 30 seconds and whenever something fails.
- `Workspace` (`screens/workspace.rs`) owns the panels. It changes the layout by editing an `Arrangement`, a plain
  description of the dock, and rebuilding the dock from it. The same description is what is saved and what presets are.
- Every action is listed once in `commands.rs`, which feeds the shortcuts, the command palette and the settings.

## Rules

- Network and file work never runs on the UI thread. It runs on a Tokio runtime and answers through channels.
- Server replies, file names and file contents are untrusted: no panics, bounded memory, and no remote name may lead
  outside the folder the user chose.
- Libraries return typed errors made with `thiserror`. Messages say what happened and what to try next.
- No `unwrap` or `expect` outside tests, except on data embedded in the program.
- Tests use temporary folders, an in-memory secret store and `testserver`. They never touch real servers or real app data.

## Decisions

- SFTP, FTP and FTPS. S3 is left out for now, but everything above `RemoteFs` is independent of the protocol.
- Unknown SSH host keys are shown to the user before connecting. A changed key is refused with a
  warning until the user accepts the new one. FTPS certificates that can't be verified ask first too.
- Passwords and passphrases go to the system keychain or last for the session. They are never written to a file or a log.
- Transfers open their own connections, so browsing stays quick during a long transfer.
- Downloads are written to a `.quay-part` file and renamed when complete.
- `.design/tokens.json` is the source of truth for colors. The design is dark only.
- The `*-corrected.png` screens in `.design/reference` are the target. The others show layout bugs of the mockup.
