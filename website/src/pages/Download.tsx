import {FaApple, FaLinux, FaWindows} from "react-icons/fa6";
import {LuDownload} from "react-icons/lu";
import {Spinner} from "@heroui/react";
import Command from "../components/Command.tsx";
import {RELEASES, REPOSITORY} from "../lib/links.ts";
import {usePage} from "../lib/page.ts";
import {DOWNLOAD} from "../lib/pages.ts";
import {type Release, type System, useRelease, visitorSystem} from "../lib/release.ts";
import {megabytes, PACKAGES, processorName, SYSTEM_NAMES} from "../lib/systems.ts";

const ICONS = {windows: FaWindows, macos: FaApple, linux: FaLinux};
const INSTALL = "curl -fsSL https://raw.githubusercontent.com/Drew-Chase/quay-sftp/master/installer.sh | sh";
const BUILD = `git clone ${REPOSITORY}\ncd quay-sftp\ncargo run --release --package quay-sftp`;
const LINK = "text-ink underline decoration-line-strong underline-offset-4 hover:decoration-accent";

export default function Download()
{
    usePage(DOWNLOAD);
    const state = useRelease();
    const release = state.status === "ready" ? state.release : null;
    return (
        <main className="relative">
            <div aria-hidden className="harbor-lights absolute inset-x-0 top-0 h-[42rem]"/>
            <div aria-hidden className="harbor absolute inset-x-0 top-0 h-[42rem]"/>
            <div className="relative mx-auto max-w-[1240px] px-5 pt-14 pb-24 sm:px-8 sm:pt-20">
                <h1 className="text-5xl font-bold tracking-[-0.045em] sm:text-6xl">
                    Download<span className="text-accent">.</span>
                </h1>
                <div className="mt-5 mb-12 max-w-[60ch] text-lg leading-relaxed text-ink-2" aria-live="polite">
                    {state.status === "loading" && <Spinner size="sm" aria-label="Looking for the newest release"/>}
                    {state.status === "failed" && (
                        <p>The newest release could not be looked up. You can find every download <a className={LINK} href={RELEASES}>on GitHub</a>.</p>
                    )}
                    {state.status === "none" && (
                        <p>Quay has no release yet. You can run it from source today, and these are the packages the first release will come in.</p>
                    )}
                    {release && (
                        <p>
                            Version {release.version}, from {new Date(release.published).toLocaleDateString("en", {dateStyle: "long"})}.{" "}
                            <a className={LINK} href={release.page}>What changed</a>
                        </p>
                    )}
                </div>
                {state.status === "none" && <div className="mb-14 max-w-2xl"><FromSource/></div>}
                <div className="grid gap-4 lg:grid-cols-3">
                    {order().map(system => <Packages key={system} system={system} release={release}/>)}
                </div>
                {release && <Notes release={release}/>}
            </div>
        </main>
    );
}

/** The visitor's own system goes first. */
function order(): System[]
{
    const own = visitorSystem();
    const all: System[] = ["windows", "macos", "linux"];
    return own ? [own, ...all.filter(system => system !== own)] : all;
}

function Packages({system, release}: {system: System; release: Release | null})
{
    const Icon = ICONS[system];
    return (
        <section className="rounded-[10px] border border-line bg-raised">
            <h2 className="flex items-center gap-3 border-b border-line px-5 py-4 text-lg font-semibold">
                <Icon aria-hidden/> {SYSTEM_NAMES[system]}
            </h2>
            <ul className="divide-y divide-line px-5">
                {PACKAGES[system].map(({ending, name}) => (
                    <li key={ending} className="py-3.5">
                        <span className="text-sm text-ink-2">{name}</span>
                        <div className="mt-1.5 flex flex-wrap gap-x-5 gap-y-1.5 font-mono text-[13px]">
                            {release ? <Files release={release} system={system} ending={ending}/> : (
                                <span className="text-ink-3">
                                    {processorName({system, processor: "x86_64"})}, {processorName({system, processor: "aarch64"})}
                                </span>
                            )}
                        </div>
                    </li>
                ))}
            </ul>
        </section>
    );
}

function Files({release, system, ending}: {release: Release; system: System; ending: string})
{
    const files = release.files.filter(file => file.system === system && file.ending === ending);
    if (files.length === 0) return <span className="text-ink-3">Not in this release</span>;
    return files.map(file => (
        <a key={file.name} href={file.url} className="flex items-center gap-2 text-accent hover:underline">
            <LuDownload aria-hidden/> {processorName(file)} <span className="text-ink-3">{megabytes(file.size)}</span>
        </a>
    ));
}

function Notes({release}: {release: Release})
{
    return (
        <div className="mt-14 grid gap-12 lg:grid-cols-2">
            <div>
                <h2 className="mb-3 text-xl font-semibold">One line on Linux</h2>
                <p className="mb-4 leading-relaxed text-ink-2">This installs the newest release for your user, without root access.</p>
                <Command text={INSTALL}/>
            </div>
            <div>
                <h2 className="mb-3 text-xl font-semibold">Expect a warning</h2>
                <p className="leading-relaxed text-ink-2">
                    The packages are not signed yet, so Windows and macOS ask before the first start.
                    {release.checksums && <> You can compare your download with the <a className={LINK} href={release.checksums}>SHA-256 checksums</a>.</>}
                </p>
            </div>
        </div>
    );
}

function FromSource()
{
    return (
        <>
            <Command text={BUILD}/>
            <p className="mt-3 text-sm text-ink-3">
                Needs Rust. <a className={LINK} href={`${REPOSITORY}#building`}>The readme</a> lists what each system needs beyond that.
            </p>
        </>
    );
}
