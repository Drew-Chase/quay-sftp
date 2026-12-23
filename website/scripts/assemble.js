// Puts the PHP side beside the built pages, so that dist/ is exactly what goes on the server.
import {cpSync} from "node:fs";

for (const path of ["api", "vendor", ".htaccess"])
{
    cpSync(path, `dist/${path}`, {recursive: true});
}
