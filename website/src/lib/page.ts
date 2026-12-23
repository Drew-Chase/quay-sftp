import {useEffect} from "react";
import {useLocation} from "react-router-dom";
import {type Page, SITE} from "./pages.ts";

/** Names the page, and shows the part of it that the link asked for. */
export function usePage({title, path}: Pick<Page, "title"> & Partial<Page>)
{
    const {hash} = useLocation();
    useEffect(() =>
    {
        document.title = title;
        if (path) document.querySelector("link[rel=canonical]")?.setAttribute("href", SITE + path);
    }, [title, path]);
    useEffect(() =>
    {
        const target = hash ? document.getElementById(hash.slice(1)) : null;
        if (target) target.scrollIntoView();
        else window.scrollTo(0, 0);
    }, [hash]);
}
