import type {ReactNode} from "react";
import {Kbd} from "@heroui/react";
import {LuDownload, LuGithub} from "react-icons/lu";
import ButtonLink from "../components/ButtonLink.tsx";
import Workspace from "../components/Workspace.tsx";
import {REPOSITORY} from "../lib/links.ts";
import {usePage} from "../lib/page.ts";
import {useRelease, visitorSystem} from "../lib/release.ts";
import {SYSTEM_NAMES} from "../lib/systems.ts";

const MOD = visitorSystem() === "macos" ? "⌘" : "Ctrl";

const KEYS: [string[], string][] = [
    [[MOD, "P"], "Find any command or folder"],
    [["F6"], "Go to the next panel"],
    [["Ctrl", "Tab"], "Go to the next tab"],
    [["Ctrl", "`"], "Show or hide the terminal"],
    [["Alt", "←"], "Go back a folder"],
    [["Shift", "F10"], "Open the menu of the selected file"]
];

const PROMISES: [string, string][] = [
    ["It checks who it is talking to", "An unknown server shows its key before you connect. If a known key changes, Quay stops, sends nothing and tells you."],
    ["Passwords stay out of files", "They go to your system's keychain, or are forgotten when you close the app. They are never written to a file or a log."],
    ["Half a download never looks whole", "Files arrive under a temporary name and get their real one when every byte is there."],
    ["Your colleague's edit is safe", "If a file changed on the server while you had it open, Quay asks before it saves over it."],
    ["Previews stay on your computer", "HTML and Markdown open without running scripts or loading anything from the web."]
];

export default function Home()
{
    usePage("Quay: an SFTP and FTP browser with a shell and an editor");
    return (
        <main>
            <Hero/>
            <Previews/>
            <Keyboard/>
            <Security/>
            <Closing/>
        </main>
    );
}

function Section({id, children}: {id?: string; children: ReactNode})
{
    return (
        <section id={id} className="border-t border-line">
            <div className="mx-auto max-w-[1240px] px-5 py-20 sm:px-8 sm:py-28">{children}</div>
        </section>
    );
}

function Heading({children}: {children: ReactNode})
{
    return <h2 className="max-w-[18ch] text-3xl font-semibold tracking-tight text-balance sm:text-[2.6rem] sm:leading-[1.08]">{children}</h2>;
}

function Buttons()
{
    const release = useRelease();
    const system = visitorSystem();
    const label = release.status === "ready" && system ? `Download for ${SYSTEM_NAMES[system]}` : "Download";
    return (
        <div className="flex flex-wrap items-center gap-3">
            {release.status === "none"
                ? <ButtonLink to="/download"><LuDownload aria-hidden/> Try it early</ButtonLink>
                : <ButtonLink to="/download"><LuDownload aria-hidden/> {label}</ButtonLink>}
            <ButtonLink to={REPOSITORY} variant="outline"><LuGithub aria-hidden/> View the source</ButtonLink>
        </div>
    );
}

function Hero()
{
    return (
        <section className="relative">
            <div aria-hidden className="harbor-lights absolute inset-0"/>
            <div aria-hidden className="harbor absolute inset-0"/>
            <div className="relative mx-auto max-w-[1240px] px-5 pt-14 pb-20 sm:px-8 sm:pt-20 sm:pb-28">
                <div className="mb-12 grid items-end gap-x-12 gap-y-7 lg:grid-cols-[1.15fr_1fr]">
                    <div>
                        <img src="/icon.svg" alt="" width={76} height={76} className="bob mb-6"/>
                        <h1 className="text-5xl font-bold tracking-[-0.045em] text-balance sm:text-7xl sm:leading-[0.98]">
                            Your servers, docked<span className="text-accent">.</span>
                        </h1>
                    </div>
                    <div>
                        <p className="mb-6 max-w-[46ch] text-lg leading-relaxed text-ink-2">
                            Quay is a file browser for SFTP, FTP and FTPS, with a shell and a code editor in the same
                            window. Drag the panels where you want them. It remembers.
                        </p>
                        <Buttons/>
                    </div>
                </div>
                <Workspace/>
            </div>
        </section>
    );
}

function Previews()
{
    return (
        <Section>
            <div className="grid items-center gap-12 lg:grid-cols-[1fr_1.7fr]">
                <div>
                    <Heading>See the file before you download it</Heading>
                    <p className="mt-5 max-w-[44ch] leading-relaxed text-ink-2">
                        Pictures, SVG, PDFs, Markdown and HTML open right beside the folder they are in. One shortcut
                        takes you from the preview to the source, and back.
                    </p>
                </div>
                <img
                    src="/shots/preview.webp" width={1000} height={560} loading="lazy"
                    alt="README.md shown as a formatted page beside the file list"
                    className="h-auto w-full rounded-[10px] border border-line-strong"
                />
            </div>
        </Section>
    );
}

function Keyboard()
{
    return (
        <Section id="keyboard">
            <div className="grid items-center gap-12 lg:grid-cols-[1.7fr_1fr]">
                <img
                    src="/shots/palette.webp" width={800} height={500} loading="lazy"
                    alt="The command search open over the file list, showing each command's shortcut"
                    className="h-auto w-full rounded-[10px] border border-line-strong max-lg:order-last"
                />
                <div>
                    <Heading>Leave the mouse where it is</Heading>
                    <p className="mt-5 mb-7 max-w-[44ch] leading-relaxed text-ink-2">
                        Every panel, list and menu works from the keyboard. If you do reach for the mouse, its back and
                        forward buttons go through your folders.
                    </p>
                    <dl className="border-t border-line text-sm">
                        {KEYS.map(([keys, use]) => (
                            <div key={use} className="flex items-center justify-between gap-4 border-b border-line py-2.5">
                                <dt className="order-last flex shrink-0 gap-1">
                                    {keys.map(key => <Kbd key={key} className="font-mono text-xs">{key}</Kbd>)}
                                </dt>
                                <dd className="text-ink-2">{use}</dd>
                            </div>
                        ))}
                    </dl>
                </div>
            </div>
        </Section>
    );
}

function Security()
{
    return (
        <Section id="security">
            <div className="grid gap-14 lg:grid-cols-[1fr_1.35fr]">
                <div>
                    <Heading>Careful with the servers that matter</Heading>
                    <img
                        src="/shots/key-changed.webp" width={402} height={384} loading="lazy"
                        alt="Quay's warning that a server's key has changed, with the old and the new key"
                        className="mt-10 h-auto w-full max-w-[402px] rounded-[14px]"
                    />
                </div>
                <dl className="self-end">
                    {PROMISES.map(([promise, how]) => (
                        <div key={promise} className="border-t border-line py-5 sm:grid sm:grid-cols-[1fr_1.4fr] sm:gap-8">
                            <dt className="mb-1.5 font-medium">{promise}</dt>
                            <dd className="leading-relaxed text-ink-2">{how}</dd>
                        </div>
                    ))}
                </dl>
            </div>
        </Section>
    );
}

function Closing()
{
    return (
        <Section>
            <div className="flex flex-wrap items-end justify-between gap-8">
                <div>
                    <Heading>Windows, macOS and Linux</Heading>
                    <p className="mt-5 max-w-[52ch] leading-relaxed text-ink-2">
                        A native app written in Rust, with no web view inside. Free, open source, and made for both
                        x86-64 and ARM64. It can import the servers in your SSH config.
                    </p>
                </div>
                <Buttons/>
            </div>
        </Section>
    );
}
