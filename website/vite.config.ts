import {defineConfig, type Plugin} from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import {seo} from "./seo.ts";

// Inline scripts are refused, so code added to the page on its way to the visitor doesn't run.
const POLICY = [
    "default-src 'self'",
    "script-src 'self'",
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data:",
    "font-src 'self' data:",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'none'"
].join("; ");

/** Only for the built site, because the development server needs inline scripts. */
function contentPolicy(): Plugin
{
    return {
        name: "content-policy",
        apply: "build",
        transformIndexHtml: () => [{
            tag: "meta",
            attrs: {"http-equiv": "Content-Security-Policy", content: POLICY},
            injectTo: "head-prepend"
        }]
    };
}

export default defineConfig({
    plugins: [react(), tailwindcss(), contentPolicy(), seo()],
    clearScreen: false,
    server: {
        port: 3000,
        strictPort: true,
        proxy: {
            "/api": {target: "http://localhost:8000", changeOrigin: true}
        }
    },
    build: {
        outDir: "dist/"
    }
});
