import {REPOSITORY} from "../lib/links.ts";

export default function Footer()
{
    return (
        <footer className="border-t border-line">
            <div className="mx-auto flex max-w-[1240px] flex-wrap items-center gap-x-6 gap-y-2 px-5 py-6 font-mono text-xs text-ink-3 sm:px-8">
                <span className="mr-auto">Quay is open source under the MIT license</span>
                <a className="hover:text-ink" href={REPOSITORY}>Source</a>
                <a className="hover:text-ink" href={`${REPOSITORY}/issues`}>Report a problem</a>
            </div>
        </footer>
    );
}
