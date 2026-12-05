# Putting the website live

The site's source lives in its own public repo,
https://github.com/k-aksha/kuralstudio.uxindian.com, checked out beside this one at `../kuralstudio.uxindian.com/`
in this project (the app repo ignores that folder). The site is plain HTML, CSS and JavaScript: no build step and no
server. Every animation runs in the visitor's browser. It goes on
**Cloudflare Pages (free)** at **kuralstudio.uxindian.com**. The uxindian.com
domain stays at GoDaddy; you only add one DNS record there.

## 0. Before you deploy

Edit `config.js` in the website repo (the only file you need to touch):

| Setting | Set it to |
| --- | --- |
| `github` | Already set to `https://github.com/k-aksha/KuralStudio` |
| `instagram` | Already set to `https://www.instagram.com/ux_indian/` |
| `macAsset` / `windowsAsset` | Leave as-is; release files must use these exact names |
| `version` | The version you are releasing |

Preview locally: `python3 -m http.server 4321 --directory ../kuralstudio.uxindian.com`, then open
http://localhost:4321.

## 1. Create the Pages project (about 5 minutes)

1. Sign in at dash.cloudflare.com and choose **Workers & Pages → Create → Pages**.
2. Pick one way to deploy:
   - **Connect to Git** (recommended). Choose the repo
     **k-aksha/kuralstudio.uxindian.com**, set **Framework preset: None**,
     **Build command: empty** and **Build output directory: `/`**. Every push to
     `main` then updates the site.
   - **Upload assets**. Drag the `kuralstudio.uxindian.com` folder in. Repeat the upload to update.
3. Name the project `kuralstudio`. Cloudflare gives it
   `https://kuralstudio.pages.dev`. Open it and check the page.

## 2. Add the subdomain in Cloudflare first

In the Pages project, open **Custom domains → Set up a custom domain**, then enter
`kuralstudio.uxindian.com`. Cloudflare will say the domain is not on Cloudflare and
show a CNAME target. Do this **before** step 3, or the subdomain shows an error page.

## 3. Add one record in GoDaddy

GoDaddy → **My Products → uxindian.com → DNS → Add new record**:

| Type | Name | Value | TTL |
| --- | --- | --- | --- |
| CNAME | `kuralstudio` | `kuralstudio.pages.dev` | 1 hour |

Don't touch the existing `@` or `www` records; uxindian.com keeps working as before.
Cloudflare verifies the record and issues HTTPS on its own. This usually takes
5–30 minutes. Subdomains cost nothing extra.

## 4. Analytics (optional, free, no cookie banner needed)

In Cloudflare, go to **Web Analytics → Add a site** and enter `kuralstudio.uxindian.com`.
For a Pages project, turn it on under the project's **Metrics** tab instead; no
code change is needed.

## 5. Download buttons

The buttons point at
`https://github.com/<you>/kuralstudio/releases/latest/download/<file>`. GitHub
redirects that to the newest release, so the site never needs editing for a new
version, as long as each release attaches:

- `KuralStudio-mac-arm64.dmg`
- `KuralStudio-windows-x64-setup.exe`

Until the first release exists, those links return a GitHub 404.

## Files in the website repo

| File | Purpose |
| --- | --- |
| `index.html`, `styles.css`, `main.js` | The page |
| `i18n.js` | Text in English, Tamil, Hindi, Kannada, Malayalam and Telugu (`?lang=ta` etc.) |
| `config.js` | Links and release file names |
| `assets/kuralstudio-film.mp4` | 55 s product tour with soundtrack (made from `marketing/product-tour`) |
| `assets/og.png` | The preview image shown when the link is shared |
| `_headers` | Security headers and caching for Cloudflare |
| `robots.txt`, `sitemap.xml` | Search engines |

## Re-making the product tour film

The film is built from real app screens. Start the app's dev server
(`npm run dev`, port 1420), then:

```bash
cd marketing/product-tour
node capture.mjs <path-to-puppeteer-core>   # re-capture the app screens
sound/master.sh                             # soundtrack at -16 LUFS
npm run check                               # lint, layout, contrast
npm run render                              # writes marketing/out/kuralstudio-product-tour-1080p.mp4
```

Compress it for the website (about 4.6 MB):

```bash
ffmpeg -i marketing/out/kuralstudio-product-tour-1080p.mp4 -c:v libx264 -preset slow -crf 25 \
  -tune animation -pix_fmt yuv420p -c:a aac -b:a 128k -movflags +faststart \
  ../kuralstudio.uxindian.com/assets/kuralstudio-film.mp4
```

Requires FFmpeg and Chrome; Node 24 is fetched on the fly by `npx`. The older 30 s
teaser lives in `marketing/launch-video`.
