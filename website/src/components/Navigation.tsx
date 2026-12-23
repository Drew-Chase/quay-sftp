import {Link} from "react-router-dom";
import {LuGithub} from "react-icons/lu";
import {REPOSITORY} from "../lib/links.ts";

const LINK = "text-ink-2 transition-colors hover:text-ink";

export default function Navigation()
{
    return (
        <header className="sticky top-0 z-40 border-b border-line bg-black/70 backdrop-blur-lg">
            <nav aria-label="Main" className="mx-auto flex h-14 max-w-[1240px] items-center gap-5 px-5 text-sm sm:gap-7 sm:px-8">
                <Link to="/" className="mr-auto flex items-center gap-2.5 text-base font-semibold tracking-tight">
                    <img src="/icon.svg" alt="" width={28} height={28}/>
                    Quay
                </Link>
                <Link to="/#keyboard" className={`${LINK} hidden sm:block`}>Keyboard</Link>
                <Link to="/#security" className={`${LINK} hidden sm:block`}>Security</Link>
                <Link to="/download/" className={LINK}>Download</Link>
                <a href={REPOSITORY} className={`${LINK} flex items-center gap-2`}>
                    <LuGithub aria-hidden/> GitHub
                </a>
            </nav>
        </header>
    );
}
