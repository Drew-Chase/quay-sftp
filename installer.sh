#!/bin/sh
set -eu

repository="Drew-Chase/quay-sftp"
app_id="io.github.drew_chase.Quay"
app_name="Quay"
program="quay-sftp"
arch_packages="libxcb libxkbcommon libxkbcommon-x11 wayland vulkan-icd-loader"

usage() {
  cat <<'USAGE'
Installs Quay for your user on Arch Linux and other Linux systems.

Usage: installer.sh [options]

  --version VERSION  Install this version instead of the newest
  --file PATH        Install from a downloaded .tar.gz instead of GitHub
  --uninstall        Remove the app and keep its settings and saved connections
  --help             Show this help
USAGE
}

say() {
  printf '%s\n' "$*"
}

fail() {
  printf 'installer.sh: %s\n' "$*" >&2
  exit 1
}

has() {
  command -v "$1" >/dev/null 2>&1
}

download() {
  if has curl; then
    curl --fail --silent --show-error --location --proto '=https' --output "$2" "$1"
  elif has wget; then
    wget --quiet --https-only --output-document="$2" "$1"
  else
    fail "curl or wget is needed to download the app."
  fi
}

find_processor() {
  case "$(uname -m)" in
    x86_64 | amd64) say x86_64 ;;
    aarch64 | arm64) say aarch64 ;;
    *) fail "$app_name has no build for $(uname -m) processors." ;;
  esac
}

find_newest_version() {
  download "https://api.github.com/repos/$repository/releases/latest" "$work/latest.json" ||
    fail "No release could be read from https://github.com/$repository. Download the .tar.gz yourself and use --file."
  sed -n 's/.*"tag_name"[^"]*"v\([^"]*\)".*/\1/p' "$work/latest.json" | head -n 1
}

fetch_archive() {
  [ -n "$version" ] || version="$(find_newest_version)"
  version="${version#v}"
  case "$version" in
    "" | *[!0-9A-Za-z.+-]*) fail "\"$version\" is not a version." ;;
  esac
  name="$program-v$version-linux-$(find_processor).tar.gz"
  address="https://github.com/$repository/releases/download/v$version"
  say "Downloading $app_name $version"
  download "$address/$name" "$work/$name" || fail "$name could not be downloaded."
  download "$address/SHA256SUMS.txt" "$work/SHA256SUMS.txt" || fail "The checksums could not be downloaded."
  expected="$(awk -v name="$name" '$2 == name { print $1 }' "$work/SHA256SUMS.txt")"
  actual="$(sha256sum "$work/$name" | cut -d ' ' -f 1)"
  [ -n "$expected" ] || fail "The release has no checksum for $name."
  [ "$expected" = "$actual" ] || fail "The download is damaged. Try again."
  archive="$work/$name"
}

install_libraries() {
  if has pacman; then
    missing="$(pacman -T $arch_packages || true)"
    [ -n "$missing" ] || return 0
    missing="$(printf '%s' "$missing" | tr '\n' ' ')"
    say "$app_name needs these packages: $missing"
    if has sudo && [ -t 1 ] && [ -r /dev/tty ] && sudo pacman -S --needed $missing </dev/tty; then
      return 0
    fi
    say "Install them with: sudo pacman -S --needed $missing"
  elif has ldd; then
    missing="$(ldd "$home/$program" 2>/dev/null | awk '/not found/ { print $1 }' | sort -u | tr '\n' ' ')"
    [ -z "$missing" ] || say "Install the packages that hold these libraries before you open $app_name: $missing"
  fi
}

desktop_path() {
  printf '"%s"' "$(printf '%s' "$1" | sed -e 's/[\\"`$]/\\\\&/g' -e 's/%/%%/g')"
}

write_desktop_file() {
  mkdir -p "$applications"
  cat >"$desktop_file" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Quay
GenericName=SFTP and FTP browser
Comment=Browse, transfer and edit files over SFTP and FTP
Exec=$(desktop_path "$command_path")
Icon=io.github.drew_chase.Quay
Terminal=false
Categories=Network;FileTransfer;
Keywords=SFTP;FTP;FTPS;SSH;Transfer;
StartupWMClass=io.github.drew_chase.Quay
DESKTOP
}

write_icon() {
  mkdir -p "$icons"
  cat >"$icon_file" <<'ICON'
<svg viewBox="0 0 96 96" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
    <defs>
        <linearGradient id="qmark-g" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stop-color="hsl(188.4, 100%, 60.8%)"/>
            <stop offset="100%" stop-color="hsl(199.5, 100%, 36.9%)"/>
        </linearGradient>
        <linearGradient id="qmark-s" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="#1a1a1e"/>
            <stop offset="100%" stop-color="#050505"/>
        </linearGradient>
    </defs>
    <rect x="6" y="6" width="84" height="84" rx="22" fill="url(#qmark-s)" stroke="rgba(255,255,255,0.08)" stroke-width="1.2"/>
    <circle cx="48" cy="46" r="20" fill="none" stroke="url(#qmark-g)" stroke-width="6"/>
    <path d="M56 56 L70 70" stroke="url(#qmark-g)" stroke-width="6" stroke-linecap="round"/>
    <path d="M14 78 Q 24 74 34 78 T 54 78 T 74 78" fill="none" stroke="hsl(198.3, 100%, 22.5%)" stroke-width="1.5" stroke-linecap="round" opacity="0.6"/>
    <path d="M14 84 Q 24 80 34 84 T 54 84 T 74 84" fill="none" stroke="hsl(198.3, 100%, 22.5%)" stroke-width="1.5" stroke-linecap="round" opacity="0.3"/>
</svg>
ICON
}

refresh_launcher() {
  if has update-desktop-database; then
    update-desktop-database "$applications" >/dev/null 2>&1 || true
  fi
}

install_app() {
  has tar || fail "tar is needed to unpack the app."
  if [ -n "$archive" ]; then
    [ -f "$archive" ] || fail "$archive does not exist."
  else
    fetch_archive
  fi
  mkdir "$work/unpacked"
  tar -xzf "$archive" -C "$work/unpacked" --strip-components=1 || fail "$archive could not be unpacked."
  [ -f "$work/unpacked/$program" ] || fail "$archive does not hold $app_name."
  chmod 755 "$work/unpacked/$program"

  if [ -e "$command_path" ] && [ ! -L "$command_path" ]; then
    fail "$command_path already exists and was not made by this script. Move it away first."
  fi
  mkdir -p "$home" "$commands"
  for file in "$work/unpacked"/*; do
    target="$home/${file##*/}"
    cp "$file" "$target.new"
    mv -f "$target.new" "$target"
  done
  ln -sfn "$home/$program" "$command_path"
  write_desktop_file
  write_icon
  refresh_launcher
  install_libraries

  say "Installed $app_name. Open it from your launcher, or run $program."
  case ":$PATH:" in
    *":$commands:"*) ;;
    *) say "$commands is not in your PATH, so the $program command needs its full path: $command_path" ;;
  esac
}

uninstall_app() {
  if [ ! -d "$home" ] && [ ! -e "$desktop_file" ]; then
    say "$app_name was not installed by this script."
    return 0
  fi
  if [ "$(readlink "$command_path" 2>/dev/null)" = "$home/$program" ]; then
    rm -f "$command_path"
  fi
  for file in "$program" LICENSE THIRD-PARTY-LICENSES.txt JetBrainsMono-OFL.txt Inter-OFL.txt; do
    rm -f "$home/$file"
  done
  rmdir "$home" 2>/dev/null || true
  rm -f "$desktop_file" "$icon_file"
  refresh_launcher
  say "Removed $app_name. Its settings and saved connections are still there."
}

main() {
  version=""
  archive=""
  action="install"
  while [ $# -gt 0 ]; do
    case "$1" in
      --version | --file)
        [ $# -gt 1 ] || fail "$1 needs a value."
        if [ "$1" = --version ]; then version="$2"; else archive="$2"; fi
        shift
        ;;
      --uninstall) action="uninstall" ;;
      --help | -h)
        usage
        return 0
        ;;
      *) fail "Unknown option $1. Use --help to see them all." ;;
    esac
    shift
  done

  [ "$(uname -s)" = Linux ] || fail "This script is for Linux."
  [ "$(id -u)" -ne 0 ] || fail "Run this as your own user, without sudo."
  [ -n "${HOME:-}" ] || fail "HOME is not set."

  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  home="$HOME/.local/lib/$program"
  commands="$HOME/.local/bin"
  command_path="$commands/$program"
  applications="$data/applications"
  desktop_file="$applications/$app_id.desktop"
  icons="$data/icons/hicolor/scalable/apps"
  icon_file="$icons/$app_id.svg"

  if [ "$action" = uninstall ]; then
    uninstall_app
    return 0
  fi
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM
  install_app
}

main "$@"
