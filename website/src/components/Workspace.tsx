import {Tabs} from "@heroui/react";

const LAYOUTS = [
    {
        id: "all",
        name: "Everything",
        shot: "all",
        alt: "Quay with a server's files, a shell below them and server.js open in the editor",
        note: "Files, shell and editor share one window and one sign-in."
    },
    {
        id: "files",
        name: "Files only",
        shot: "files",
        alt: "Quay listing a project folder with sizes, dates, permissions and owners",
        note: "Sort, filter, rename, change permissions, or drop files in to upload them."
    },
    {
        id: "terminal",
        name: "Terminal below",
        shot: "terminal",
        alt: "Quay with a shell docked below the file list",
        note: "A real shell on the same server, already in reach of the files you are looking at."
    },
    {
        id: "editor",
        name: "Editor beside",
        shot: "editor",
        alt: "Quay with server.js open in the code editor beside the file list",
        note: "Open a file, change it and save. It goes straight back to the server."
    }
];

/** The app's own layouts, to switch between like its tabs. */
export default function Workspace()
{
    return (
        <Tabs className="dock-tabs gap-0 overflow-hidden rounded-[10px] border border-line-strong bg-panel shadow-[0_40px_120px_-30px_oklch(0.78_0.15_230/0.28)]">
            <Tabs.ListContainer className="overflow-x-auto border-b border-line [scrollbar-width:none]">
                <Tabs.List aria-label="Layouts">
                    {LAYOUTS.map(({id, name}) => (
                        <Tabs.Tab key={id} id={id}>{name}<Tabs.Indicator/></Tabs.Tab>
                    ))}
                </Tabs.List>
            </Tabs.ListContainer>
            {LAYOUTS.map(({id, shot, alt, note}) => (
                <Tabs.Panel key={id} id={id} className="settle m-0! p-0!">
                    <img src={`/shots/${shot}.webp`} alt={alt} width={1200} height={750} className="block h-auto w-full"/>
                    <p className="border-t border-line px-4 py-3 text-sm text-ink-2">{note}</p>
                </Tabs.Panel>
            ))}
        </Tabs>
    );
}
