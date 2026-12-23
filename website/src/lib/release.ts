import {useEffect, useState} from "react";

export type System = "windows" | "macos" | "linux";

export interface ReleaseFile
{
    name: string;
    system: System;
    processor: "x86_64" | "aarch64";
    ending: string;
    size: number;
    url: string;
}

export interface Release
{
    version: string;
    page: string;
    published: string;
    checksums: string | null;
    files: ReleaseFile[];
}

export type ReleaseState =
    | {status: "loading"}
    | {status: "failed"}
    | {status: "none"}
    | {status: "ready"; release: Release};

let request: Promise<ReleaseState> | undefined;

async function load(): Promise<ReleaseState>
{
    try
    {
        const response = await fetch("/api/releases/latest");
        if (!response.ok) return {status: "failed"};
        const {release} = await response.json() as {release: Release | null};
        return release ? {status: "ready", release} : {status: "none"};
    } catch
    {
        return {status: "failed"};
    }
}

/** The newest release, asked for once per visit. */
export function useRelease(): ReleaseState
{
    const [state, setState] = useState<ReleaseState>({status: "loading"});
    useEffect(() =>
    {
        request ??= load();
        let isShown = true;
        void request.then(result => isShown && setState(result));
        return () =>
        {
            isShown = false;
        };
    }, []);
    return state;
}

/** The visitor's system, or null on a phone or something unknown. */
export function visitorSystem(): System | null
{
    const agent = navigator.userAgent;
    if (/Android|iPhone|iPad|iPod/.test(agent)) return null;
    if (agent.includes("Windows")) return "windows";
    if (agent.includes("Mac")) return "macos";
    if (agent.includes("Linux") || agent.includes("X11")) return "linux";
    return null;
}
