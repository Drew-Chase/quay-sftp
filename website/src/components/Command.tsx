import {useState} from "react";
import {Button} from "@heroui/react";
import {LuCheck, LuCopy} from "react-icons/lu";

/** Lines for a shell, with a button that copies them. */
export default function Command({text}: {text: string})
{
    const [isCopied, setIsCopied] = useState(false);

    async function copy()
    {
        try
        {
            await navigator.clipboard.writeText(text);
            setIsCopied(true);
            setTimeout(() => setIsCopied(false), 1600);
        } catch
        {
            // The text can still be selected by hand.
        }
    }

    return (
        <div className="flex items-start gap-2 rounded-lg border border-line bg-raised p-2 pl-4">
            <pre className="min-w-0 flex-1 overflow-x-auto py-2 font-mono text-[13px] leading-relaxed text-ink">{text}</pre>
            <Button isIconOnly size="sm" variant="ghost" aria-label={isCopied ? "Copied" : "Copy"} onPress={copy}>
                {isCopied ? <LuCheck aria-hidden/> : <LuCopy aria-hidden/>}
            </Button>
        </div>
    );
}
