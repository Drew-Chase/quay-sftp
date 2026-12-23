# quayapp.com

The website of Quay, made from [tavern-php-template](https://github.com/Drew-Chase/tavern-php-template): React 19,
Tailwind CSS 4 and HeroUI 3 in `src`, and a small PHP API made with Slim in `api`.

It needs Node.js 24, pnpm, PHP 8.2 or newer and Composer.

```sh
just website         # http://localhost:3000
just website-build   # writes website/dist
```

`/api/releases/latest` reads the newest release from GitHub and keeps the answer for ten minutes. The download page
fills itself from it, so a new release needs no change here. The package names have to match those of `tools/packager`.

The pictures in `public/shots` are of the real app, connected to `just testserver`.

## Going live

`.github/workflows/website.yml` builds and uploads `dist` when `website/` changes on `master`, or when it is run by hand.

| Name | Kind | Use |
|---|---|---|
| `WEBSITE_HOST` | secret | The FTP server. `quayapp.com` itself doesn't work while Cloudflare proxies it, because FTP doesn't pass through |
| `WEBSITE_FTP_USERNAME`, `WEBSITE_FTP_PASSWORD` | secret | The FTP account |
| `WEBSITE_FTP_PROTOCOL` | variable, optional | `ftps` unless set. `ftp` sends the password unencrypted |
| `WEBSITE_FTP_FOLDER` | variable, optional | The site's folder, ending in `/`. The account's start folder unless set |

Apache reads the uploaded `.htaccess`. For nginx, put `nginx.conf` into the site's settings by hand once.

## Search and link previews

`src/lib/pages.ts` lists the pages with their titles and descriptions. `seo.ts` turns that list into the tags for search
engines, Facebook, X, Discord and others, one HTML file per page, and `sitemap.xml`. Add a new page there and in
`src/main.tsx`. The picture for shared links is `public/og.jpg`, 1200 × 630.
