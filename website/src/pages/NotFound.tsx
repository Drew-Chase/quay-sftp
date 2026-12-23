import ButtonLink from "../components/ButtonLink.tsx";
import {usePage} from "../lib/page.ts";

export default function NotFound()
{
    usePage({title: "Page not found"});
    return (
        <main className="mx-auto min-h-[65vh] max-w-[1240px] px-5 py-24 sm:px-8">
            <meta name="robots" content="noindex"/>
            <h1 className="text-4xl font-bold tracking-tight sm:text-5xl">Nothing is docked here</h1>
            <p className="mt-4 mb-8 text-lg text-ink-2">This address doesn't lead to a page. It may have moved.</p>
            <ButtonLink to="/">Go to the start</ButtonLink>
        </main>
    );
}
