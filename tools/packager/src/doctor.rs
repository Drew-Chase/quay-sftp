use std::process::{Command, Stdio};

use anyhow::{Result, ensure};

use crate::artifact::{Platform, System};
use crate::windows;

struct Tool {
    name: &'static str,
    command: Command,
    needed_for: &'static str,
}

fn tool(name: &'static str, arguments: &[&str], needed_for: &'static str) -> Tool {
    let mut parts = name.split(' ');
    let mut command = Command::new(parts.next().unwrap_or(name));
    command.args(parts).args(arguments);
    Tool {
        name,
        command,
        needed_for,
    }
}

fn tools(system: System) -> Vec<Tool> {
    let mut tools = vec![
        tool("cargo clippy", &["--version"], "just lint"),
        tool("cargo fmt", &["--version"], "just fmt"),
        tool(
            "cargo about",
            &["--version"],
            "just licenses, install it with just setup",
        ),
    ];
    match system {
        System::Windows => {
            let mut nsis = Command::new(windows::makensis());
            nsis.arg("/VERSION");
            tools.push(Tool {
                name: "NSIS",
                command: nsis,
                needed_for: "just nsis, get it from https://nsis.sourceforge.io",
            });
            tools.push(tool(
                "wix",
                &["--version"],
                "just msi, install it with just setup-packaging",
            ));
        }
        System::Linux => tools.extend([
            tool(
                "cargo deb",
                &["--version"],
                "just deb, install it with just setup-packaging",
            ),
            tool(
                "cargo generate-rpm",
                &["--version"],
                "just rpm, install it with just setup-packaging",
            ),
            tool("appimagetool", &["--version"], "just appimage"),
            tool("flatpak-builder", &["--version"], "just flatpak"),
        ]),
        System::Macos => tools.push(tool(
            "xcode-select",
            &["-p"],
            "just dmg, install it with xcode-select --install",
        )),
    }
    tools
}

fn works(command: &mut Command) -> bool {
    let started = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .status();
    started.is_ok_and(|status| status.success())
}

pub fn report() -> Result<()> {
    let mut missing = 0;
    for mut tool in tools(Platform::host()?.system) {
        if works(&mut tool.command) {
            println!("found    {}", tool.name);
        } else {
            missing += 1;
            println!("missing  {:<20} needed for {}", tool.name, tool.needed_for);
        }
    }
    ensure!(missing == 0, "{missing} tools are missing");
    Ok(())
}
