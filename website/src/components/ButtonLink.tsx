import type {ReactNode} from "react";
import {Link} from "react-router-dom";
import {buttonVariants} from "@heroui/styles";

interface ButtonLinkProps
{
    to: string;
    variant?: "primary" | "outline";
    children: ReactNode;
}

/** A link that looks like a HeroUI button. */
export default function ButtonLink({to, variant = "primary", children}: ButtonLinkProps)
{
    const className = buttonVariants({variant, size: "lg"});
    return to.startsWith("/")
        ? <Link to={to} className={className}>{children}</Link>
        : <a href={to} className={className}>{children}</a>;
}
