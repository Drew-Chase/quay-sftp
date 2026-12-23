import type {ReleaseFile, System} from "./release.ts";

export const SYSTEM_NAMES: Record<System, string> = {
    windows: "Windows",
    macos: "macOS",
    linux: "Linux"
};

/** Every kind of package, in the order to offer them. The names are those of the packager. */
export const PACKAGES: Record<System, {ending: string; name: string}[]> = {
    windows: [
        {ending: "-setup.exe", name: "Installer"},
        {ending: "-setup.msi", name: "MSI, for all users"},
        {ending: "-portable.zip", name: "Portable zip"}
    ],
    macos: [
        {ending: ".dmg", name: "Disk image"},
        {ending: "-portable.zip", name: "Portable zip"}
    ],
    linux: [
        {ending: ".AppImage", name: "AppImage"},
        {ending: ".deb", name: "Debian and Ubuntu"},
        {ending: ".rpm", name: "Fedora and openSUSE"},
        {ending: ".flatpak", name: "Flatpak"},
        {ending: ".tar.gz", name: "Portable tar.gz"}
    ]
};

export function processorName({system, processor}: Pick<ReleaseFile, "system" | "processor">): string
{
    if (system === "macos") return processor === "aarch64" ? "Apple silicon" : "Intel";
    return processor === "aarch64" ? "ARM64" : "x86-64";
}

export function megabytes(size: number): string
{
    return `${(size / 1_000_000).toFixed(1)} MB`;
}
