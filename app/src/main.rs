#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    println!("quay-sftp {}", env!("CARGO_PKG_VERSION"));
}
