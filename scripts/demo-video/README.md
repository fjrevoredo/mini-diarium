# Homepage demo video

Source of `demo-v3.av1.mp4`, `demo-v3.mp4` and `demo-v3-poster.webp` in `website/assets/` (1080p60, 32 seconds, no sound). Windows only, because the capture drives the real app through the [agent-dev sandbox](../../docs/agent-development.md).

| File | Purpose |
| --- | --- |
| `capture.mjs` | Seeds a synthetic journal and captures each app state at 3840x2160. It stops if any diary word is readable in `diary.db`. |
| `sketch.html` | The drawing in the October entry |
| `compose.html` | The edit: camera, captions, timing. `seek(t)` draws the frame at `t` seconds. |
| `compose-vertical.html` | The edit of the vertical video. Its `KEYS` list gives the times of the key sounds. |
| `capture-vertical.mjs` | Captures the same journal in a narrow window, and makes a real Markdown export |
| `compose-vertical-search.html`, `compose-vertical-export.html` | The edits of the search and export videos. They share `vertical.js` and `vertical.css`. |
| `sound.mjs` | Places recorded key presses at the times of the edit |
| `render.mjs` | Renders an edit with Edge and encodes with `ffmpeg` |

The hex view shows the real bytes of the captured journal file. Gold marks the encrypted text of the entry on screen.

## Make a new version

You need Node 22.5 or later (`node:sqlite`), Microsoft Edge, and `ffmpeg` with `libx264`, `libsvtav1` and `libwebp` on `PATH`.

The work folder is `.agent-dev/demo-video/` (ignored by Git). Download the variable font [Plus Jakarta Sans](https://github.com/google/fonts/tree/main/ofl/plusjakartasans) to `.agent-dev/demo-video/pjs.ttf` first. The repository holds no copy of the brand font.

```powershell
bun run agent:dev:start            # needs a fresh sandbox
node scripts/demo-video/capture.mjs
bun run agent:dev:stop
node scripts/demo-video/render.mjs stills 0.5,7,13,31
node scripts/demo-video/render.mjs video
```

Copy `web.av1.mp4`, `web.mp4` and `poster.webp` to `website/assets/` under a new version number, because the site caches assets by name. In `website/index.html`, update the preload link, the poster, the two sources and the fallback `<img>`. If you change the AV1 settings, compare the `codecs` value of the source with the profile and level that `ffprobe` shows. Set `HOMEPAGE_UPDATED` in `scripts/generate-website-blog.mjs` to the current date, then run `bun run website:build-static`. Browsers with AV1 support use the smaller AV1 file. Other browsers use H.264.

`master.mp4` is the high-quality original. Do not commit it: the site does not use it, and it makes each clone larger. The maintainer keeps the originals outside this repository, with the name `demo-vN-master.mp4`. Use the original for uploads to other sites, or to encode the web files again without a new capture:

```powershell
node scripts/demo-video/render.mjs encode path/to/demo-v3-master.mp4
```

## Vertical video

"Someone copies my diary file" is a 24-second video with sound for YouTube Shorts and TikTok (1080x1920, 60 fps). It uses the same capture as the homepage video.

The key sounds are the `Single Keys` files of [Keyboard Soundpack 1](https://opengameart.org/content/keyboard-soundpack-1-typing-and-single-keystrokes) by unicaegames (CC0). Copy them to `.agent-dev/demo-video/keys/` first. The repository holds no copy.

```powershell
node scripts/demo-video/render.mjs vertical-stills 0,3.5,8,13,17,23
node scripts/demo-video/render.mjs vertical
```

The result is `.agent-dev/demo-video/vertical/vertical.mp4`. The render stops if the searched word is readable in the captured `diary.db`. The hex view shows only the encrypted text of one entry. `compose-vertical.html` sets that entry in larger lines than the app at the start, so that it is readable on a phone. Entry dates and some other details are not encrypted (see [SECURITY.md](../../SECURITY.md)), so the captions must not say that nothing in the file is readable.

### Search and export videos

"I searched my diary for one word" and "What if your diary app disappears?" use a second capture. Run it after `capture.mjs`, before you stop the sandbox:

```powershell
node scripts/demo-video/capture-vertical.mjs
node scripts/demo-video/render.mjs vertical-stills 1,9,16 search
node scripts/demo-video/render.mjs vertical search
node scripts/demo-video/render.mjs vertical export
```

The results are `vertical-search/vertical-search.mp4` and `vertical-export/vertical-export.mp4` in the work folder. The capture answers the native save dialog with a path, because it cannot capture that dialog. The text in the light window is the real exported file. An export is not encrypted, so the export video must say so. Pictures go into a folder beside the text file, so do not call the export "one file".

## Dates in the capture

`capture.mjs` uses the current date. The seeded entries run from February to December 13, so capture after that day, or change the dates in `ENTRIES`.
