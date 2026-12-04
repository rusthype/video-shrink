# VideoShrink

![VideoShrink interface](docs/screenshot.png)

A video compression tool built on ffmpeg — **Tauri 2 (Rust) + HTML/CSS/JS**.
For macOS, Windows and Linux. It shrinks videos of several hundred megabytes
quickly while keeping quality under your control.

The interface is available in Uzbek and Russian (the screenshot shows Uzbek).

## Features

- **Input**: drag & drop or file picker, multiple files in a queue
- **Trim**: mark the start and end on the timeline
- **Lossless cut** ("copy" mode): cuts the marked range without re-encoding, in seconds and with
  no quality loss; the start moves back to the previous keyframe
- **Join**: concatenates the queued videos (for example, a camera recording saved in pieces)
  into one file without re-encoding; they must share codec, frame size and audio format
- **Split into parts**: keeps every part under 49 MB or 2000 MB (Telegram limits)
- **Preview for any format**: files the web view cannot play (camera exports such as
  MPEG-PS, and videos on Linux) are previewed as frames taken by ffmpeg, without sound
- **Quality**: CRF 18–32 (manual) or a **target size** (for example, 49 MB for Telegram) using 2-pass encoding
- **Resolution**: original / 1080p / 720p / 480p / 360p
- **FPS**: original / 60 / 30 / 24 / 15 / **1** (slideshow)
- **Crop**: centered 1:1 / 4:5 / 9:16 / 16:9; **rotate** 90° / 180° / 270°
- **Playback speed**: 0.5× – 4× (audio pitch is preserved)
- **Audio extraction**: MP3 or M4A
- **GPU encoding**: VideoToolbox / NVENC / QSV / AMF / VAAPI, CRF mode only;
  a working encoder is detected with a test encode
- **Settings are remembered**, and you can save your own presets
- **Codecs**: H.264 (mp4), H.265 (mp4), VP9 (webm)
- **Audio**: 192k / 128k / 96k / 64k, or removed entirely
- **Built-in presets**: original quality, Telegram, Reels, YouTube, smallest
- **Estimated size** before you start
- **Progress**: percentage, speed, time remaining; cancel at any time
- **Batch**: compress the whole queue one file after another
- **Languages**: Uzbek / Russian (switch in the settings button at the top); strings live in
  `ui/i18n.js`, and `npm test` checks that the translation is complete
- **Auto-update**: when a new version is published, the app can update itself

## ffmpeg

The app **ships with its own ffmpeg and ffprobe** (FFmpeg 9.1), so users do not need to
install anything. `npm run prepare:ffmpeg` downloads the build for the current OS, checks
its SHA-256 and copies it into `src-tauri/binaries/`. URLs and checksums are pinned in
`scripts/prepare-ffmpeg.mjs`:

| Platform | Build |
|---|---|
| macOS (arm64, x64) | [ffmpeg.martin-riedl.de](https://ffmpeg.martin-riedl.de) |
| Linux x64 | [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds) (GPL) |
| Windows x64 | [gyan.dev](https://github.com/GyanD/codexffmpeg/releases) (essentials) |

Only builds **without** `--enable-nonfree` may be used, otherwise they cannot be redistributed.

Lookup order:

1. `binaries/` inside the application resources (the normal path)
2. The `VIDEOSHRINK_FFMPEG_DIR` environment variable
3. `PATH`
4. Common locations: `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/bin`, `C:\Program Files\ffmpeg\bin`

Input files are opened with a `file`-only protocol whitelist and a container whitelist, so a
playlist disguised as a video cannot pull in other files or reach the network.

## Running from source

```bash
npm install
npm run dev        # development mode (ffmpeg is prepared automatically)
npm run build      # build .app / .msi / .deb / .AppImage
```

`prepare:ffmpeg` runs automatically before `npm run dev` and `npm run build`.
To run it by hand: `npm run prepare:ffmpeg`.

## Tests

```bash
npm test                    # translation completeness
npm run prepare:ffmpeg      # needed by the tests that run real ffmpeg
cargo test -p ffmpeg-core   # core
```

The core also works from the command line (no GUI, useful for automation):

```bash
cargo run -p ffmpeg-core --bin vs-cli -- probe video.mp4
cargo run -p ffmpeg-core --bin vs-cli -- run spec.json
cargo run -p ffmpeg-core --bin vs-cli -- join out.mp4 a.json b.json
```

## Architecture

```
video-shrink/
├── core/                  # ffmpeg handling (independent of Tauri)
│   └── src/lib.rs         # probe, build_plan, run, progress
├── src-tauri/             # Tauri shell
│   ├── src/main.rs        # commands + events
│   └── binaries/          # ffmpeg/ffprobe to be bundled
├── ui/                    # interface (no build step)
│   ├── index.html
│   ├── styles.css
│   ├── i18n.js
│   └── app.js
└── .github/workflows/     # CI build for 4 platforms
```

Why it is laid out this way:

- **`core` is a separate crate**: the ffmpeg logic is tested without the GUI and works from the CLI
- **The UI is plain HTML/CSS/JS**: no build step, fast iteration, small size
- **Tauri, not Electron**: it uses the system's own WebView

## Memory (RAM): why Tauri?

| Approach | Approximate RAM | Verdict |
|---|---|---|
| **Tauri** (used here) | ~120–250 MB | chosen |
| Electron | ~300–500 MB | rejected: heavy, ships with Chromium |
| Flutter desktop | ~150–300 MB | rejected: brings its own engine |
| Qt / QML | ~100–200 MB | trade-off: C++ complexity |
| **egui / Slint (pure Rust)** | ~50–120 MB | trade-off: lightest GUI, but video preview and a polished UI are hard |
| Terminal (CLI) | ~20–40 MB | lightest, but no UI |

Tauri uses **WKWebView** on macOS, **WebView2** on Windows and **WebKitGTK** on Linux.
These are already part of the system and share memory, so it needs 2–4× less RAM
than Electron.

If RAM ever becomes critical, the UI could be moved to **Slint** or **egui** (the Rust
core stays the same), but video preview would then need native decoding, which is a
project of its own.

Other savings already in place:

- at most 2 thumbnails are generated at the same time
- video is not preloaded (`preload="metadata"`); it is opened only when selected
- memory does not grow even with 100 files in the queue (text and thumbnails only)

## Auto-update

`tauri-plugin-updater` is wired in:

1. On startup the app checks `latest.json`
2. If there is a new version, an update banner appears at the bottom
3. Download progress is shown as a percentage, then the app restarts
4. The download is verified with a signature (minisign), so a forged update is not installed

### Keys

```bash
npx tauri signer generate -w .secrets/videoshrink.key -p "a strong password"
```

- **Private key**: `.secrets/videoshrink.key`, never committed (`.gitignore`)
- **Password**: `.secrets/videoshrink.key.password`, also ignored
- **Public key**: in `tauri.conf.json → plugins.updater.pubkey`
- Local builds pick up both automatically through `scripts/build.mjs`
- CI reads them from GitHub secrets, and **only the release job's signing step** sees them:
  the build jobs (which run third-party build scripts) have no key and a read-only token

| Secret | Value |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | the contents of `.secrets/videoshrink.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | the password |

### Endpoint

```json
"endpoints": ["https://github.com/rusthype/video-shrink/releases/latest/download/latest.json"]
```

To release a new version, bump the version in `tauri.conf.json` and `package.json`,
then run `git tag v0.1.1 && git push origin v0.1.1`. CI creates a **draft** release;
apps see the update only after the release is **published**.

## Cross-platform builds

`.github/workflows/build.yml` is a GitHub Actions matrix:

| Runner | Output |
|---|---|
| `macos-15-intel` | Intel Mac `.dmg` |
| `macos-latest` | Apple Silicon `.dmg` |
| `ubuntu-22.04` | `.deb` + `.AppImage` + `.rpm` |
| `windows-latest` | `.msi` + `.exe` |

Each runner downloads the ffmpeg binaries for its own platform. Artifacts appear under
Actions → Artifacts. Pushing a `v*` tag (it must match the version in `tauri.conf.json`)
also signs the updater files, writes `latest.json` and creates a draft release.

Local build (macOS):

```bash
npm run build     # the signing key and password are picked up from .secrets/
open target/release/bundle/macos/VideoShrink.app
```

## Installation

Download the file for your system from the
[Releases](https://github.com/rusthype/video-shrink/releases) page.

- **macOS**: the app is only ad-hoc signed (not notarized). If it is blocked on first
  launch: `xattr -dr com.apple.quarantine /Applications/VideoShrink.app`
- **Windows**: if SmartScreen asks, choose "More info → Run anyway"
- **Linux**: `.deb`, `.rpm` or `.AppImage`. GPU encoding (VAAPI) needs the graphics driver

## Test status

- macOS (Apple Silicon): encoding, VideoToolbox, crop/rotate/speed, MP3/M4A, lossless cut,
  join and split on a 21-minute camera export
- Linux (Debian 13, Intel UHD 730): `.deb` build, VAAPI H.264/H.265, compression and
  frame preview in the GUI
- Windows: CI build and tests only; not yet tried by hand

## License

The source code of VideoShrink is released under the [MIT License](LICENSE).

The app includes `ffmpeg` and `ffprobe` binaries (see the table in the ffmpeg section).
They are distributed under the **GPL v3**. That is no problem for
internal use, but if you distribute the app publicly you must follow the GPL terms
(including offering the source code).
Source code: [ffmpeg.org](https://ffmpeg.org/download.html); the build scripts and
library versions are published by each build provider linked above.

## Roadmap

- [x] Bundle ffmpeg into the app (macOS/Windows/Linux)
- [x] CI builds for macOS/Windows/Linux
- [x] Auto-update (Tauri updater + signature + latest.json)
- [ ] Manual testing on Windows
- [x] Updater endpoint connected to the repository
- [x] Crop, rotate, speed
- [x] Joining videos, lossless cut, splitting into parts
- [x] Audio extraction (mp3/m4a)
- [ ] Subtitles
- [x] Hardware acceleration (tested on macOS and Linux VAAPI; Windows GPU not yet tested)
- [x] Remembered settings and custom presets
- [ ] Code signing (Apple notarization, Windows certificate)
