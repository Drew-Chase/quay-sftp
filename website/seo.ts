import {mkdirSync, readFileSync, writeFileSync} from "node:fs";
import {join} from "node:path";
import type {Plugin} from "vite";
import {type Page, HOME, PAGES, SITE} from "./src/lib/pages.ts";

const PLACE = "<!-- search and share tags -->";
const REPOSITORY = "https://github.com/Drew-Chase/quay-sftp";
const IMAGE = {
    url: `${SITE}/og.jpg`,
    alt: "Quay showing a server's files with a shell and a code editor beside them"
};

const APP = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "Quay",
    description: HOME.description,
    url: `${SITE}/`,
    image: IMAGE.url,
    applicationCategory: "DeveloperApplication",
    operatingSystem: "Windows, macOS, Linux",
    license: `${REPOSITORY}/blob/master/LICENSE`,
    sameAs: REPOSITORY,
    author: {"@type": "Person", name: "Drew Chase", url: "https://github.com/Drew-Chase"},
    offers: {"@type": "Offer", price: 0, priceCurrency: "USD"}
};

function escaped(text: string): string
{
    return text.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;");
}

function tags({path, title, description}: Page): string
{
    const property = (name: string, content: string) => `<meta property="${name}" content="${escaped(content)}" />`;
    const named = (name: string, content: string) => `<meta name="${name}" content="${escaped(content)}" />`;
    return [
        `<title>${escaped(title)}</title>`,
        named("description", description),
        `<link rel="canonical" href="${SITE}${path}" />`,
        property("og:type", "website"),
        property("og:site_name", "Quay"),
        property("og:locale", "en_US"),
        property("og:url", SITE + path),
        property("og:title", title),
        property("og:description", description),
        property("og:image", IMAGE.url),
        property("og:image:type", "image/jpeg"),
        property("og:image:width", "1200"),
        property("og:image:height", "630"),
        property("og:image:alt", IMAGE.alt),
        named("twitter:card", "summary_large_image"),
        named("twitter:title", title),
        named("twitter:description", description),
        named("twitter:image", IMAGE.url),
        named("twitter:image:alt", IMAGE.alt),
        ...(path === HOME.path ? [`<script type="application/ld+json">${JSON.stringify(APP)}</script>`] : [])
    ].join("\n    ");
}

/**
 * Writes every page's own tags into its own HTML file, because the crawlers that make link previews don't run
 * scripts. The sitemap comes from the same list.
 */
export function seo(): Plugin
{
    let isBuild = false;
    let folder = "";
    return {
        name: "seo",
        configResolved(config)
        {
            isBuild = config.command === "build";
            folder = join(config.root, config.build.outDir);
        },
        transformIndexHtml: html => isBuild ? html : html.replace(PLACE, tags(HOME)),
        closeBundle()
        {
            const html = readFileSync(join(folder, "index.html"), "utf8");
            if (!html.includes(PLACE)) throw new Error(`index.html has no "${PLACE}"`);
            for (const page of PAGES)
            {
                mkdirSync(join(folder, page.path), {recursive: true});
                writeFileSync(join(folder, page.path, "index.html"), html.replace(PLACE, () => tags(page)));
            }
            const urls = PAGES.map(({path}) => `  <url><loc>${SITE}${path}</loc></url>`).join("\n");
            writeFileSync(
                join(folder, "sitemap.xml"),
                `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`
            );
        }
    };
}
