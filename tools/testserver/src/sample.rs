use std::fs;
use std::io;
use std::path::Path;

const FILES: &[(&str, &str)] = &[
    (
        "etc/passwd",
        "root:x:0:0:root:/root:/bin/sh\ndeploy:x:1000:1000:Deploy:/srv/api:/bin/sh\n",
    ),
    (
        "etc/nginx/nginx.conf",
        "worker_processes auto;\n\nhttp {\n    include sites/*.conf;\n}\n",
    ),
    (
        "srv/api/.env",
        "DATABASE_URL=postgres://localhost/example\nLOG_LEVEL=info\n",
    ),
    ("srv/api/.gitignore", "node_modules\n.env\ndist\n"),
    (
        "srv/api/README.md",
        "# Example API\n\nA sample project for trying out Quay.\n\n## Running\n\n```sh\nnpm start\n```\n",
    ),
    (
        "srv/api/package.json",
        "{\n  \"name\": \"example-api\",\n  \"version\": \"1.4.2\",\n  \"main\": \"server.js\",\n  \"scripts\": {\n    \"start\": \"node server.js\"\n  }\n}\n",
    ),
    ("srv/api/server.js", SERVER),
    (
        "srv/api/docker-compose.yml",
        "services:\n  api:\n    build: .\n    ports:\n      - \"3000:3000\"\n",
    ),
    (
        "srv/api/deploy.sh",
        "#!/bin/sh\nset -e\ngit pull\nnpm ci\nsystemctl restart api\n",
    ),
    (
        "srv/api/migrations/001_users.sql",
        "create table users (\n    id bigint primary key,\n    email text not null unique\n);\n",
    ),
    (
        "srv/api/src/router.js",
        "export function route(request) {\n  return request.url === \"/health\" ? \"ok\" : null;\n}\n",
    ),
    (
        "srv/api/src/db.js",
        "import pg from \"pg\";\n\nexport const pool = new pg.Pool();\n",
    ),
    (
        "srv/api/public/index.html",
        "<!doctype html>\n<title>Example</title>\n<h1>Hello</h1>\n",
    ),
    ("srv/api/config/default.yml", "port: 3000\nlog:\n  level: info\n"),
    (
        "srv/api/tests/router.test.js",
        "import { route } from \"../src/router.js\";\n",
    ),
    ("var/log/api.log", "2026-01-02T03:04:05Z INFO listening on 3000\n"),
];

const SERVER: &str = r#"import http from "node:http";
import { route } from "./src/router.js";

const port = process.env.PORT ?? 3000;

// Answers known routes and turns everything else away.
const server = http.createServer((request, response) => {
  const body = route(request);
  response.statusCode = body ? 200 : 404;
  response.end(body ?? "not found");
});

server.listen(port, () => {
  console.log(`listening on ${port}`);
});
"#;

const ARCHIVE_SIZE: usize = 24 * 1024 * 1024;

/// Fills a folder with a small made-up web project. `srv/api` is where users start.
pub fn write_sample(root: &Path) -> io::Result<()> {
    for (path, text) in FILES {
        let path = root.join(path);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)?;
    }
    let archive: Vec<u8> = (0..ARCHIVE_SIZE).map(|index| ((index * 31) >> 7) as u8).collect();
    fs::write(root.join("srv/api/backup.tar.gz"), archive)
}
