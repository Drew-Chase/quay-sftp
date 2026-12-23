import {useEffect} from "react";
import {useLocation} from "react-router-dom";

/** Names the page, and shows the part of it that the link asked for. */
export function usePage(title: string)
{
    const {hash} = useLocation();
    useEffect(() =>
    {
        document.title = title;
    }, [title]);
    useEffect(() =>
    {
        const target = hash ? document.getElementById(hash.slice(1)) : null;
        if (target) target.scrollIntoView();
        else window.scrollTo(0, 0);
    }, [hash]);
}
