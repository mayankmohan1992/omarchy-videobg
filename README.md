# Video Background for Omarchy (`mayank.videobg`)

A lightweight desktop **video/playlist background** plugin for
[Omarchy](https://github.com/basecamp/omarchy), with a top-bar switch and a
compact picker/control panel in the bottom-right corner.

- **Local videos** play through **OWE** (Omarchy's wallpaper engine, already
  installed): hardware-decoded across monitors, integrated with fullscreen
  pausing, lock screen, and theme switches.
- **YouTube videos and playlists** stream directly as the desktop background
  through the bundled pure-Rust **nvpaper** renderer (`bin/nvpaper`): HTTP Range
  streaming, lazy/fragmented MP4 demuxing, Vulkan-Video H.264 decode, optional
  Symphonia AAC audio via PipeWire/ALSA, and DMA-BUF or `wl_shm` presentation.
  Nothing is downloaded first. A legacy libmpv fallback can be enabled with
  `"streamRenderer": "mpvpaper"` if you supply your own `bin/mpvpaper`
  executable (not bundled).
- **YouTube search, playlists, and history** follow the zero-API-key approach
  of [GopherTube](https://github.com/krishnassh/gophertube): scrape YouTube's
  results page (`ytInitialData`), resolve playlists/streams with `yt-dlp`, and
  play directly. See [Inspiration & credits](#inspiration--credits).
- **Top-bar control:** left-click toggles the background on/off, middle-click
  pauses/resumes, right-click opens the picker. The accent-colored icon shows
  when video is active.
- **Picker:** search-as-you-type with clipboard link detection, playlist chips
  (local folders, `.m3u`, YouTube playlists, Recent links), history suggestions,
  loop/rescan/library controls, mute, pause/resume, prev/next, and power/off.
- **Fast switching:** URL resolution is cached in runtime memory, visible
  results and nearby playlist items are prefetched, and the active stream is
  hot-switched with `loadfile` without recreating the Wayland surface.
- **Resource-conscious:** steady playback of a 720p25 YouTube stream uses about
  **2.7% of one CPU core**, **~52–57 MiB PSS**, and **~0.28 Mbps** network on
  the reference hybrid desktop; see [Resource usage](#resource-usage).

## Inspiration & credits

This plugin was inspired by and follows the approach of
**[GopherTube](https://github.com/krishnassh/gophertube)** by
[krishnassh](https://github.com/krishnassh) — a terminal YouTube front-end with
no API key requirement. In particular:

- search results and metadata are fetched by scraping YouTube's results page
  (`ytInitialData`) instead of using the YouTube Data API;
- playlists and playable formats are resolved with `yt-dlp`;
- history/liked-style links are kept locally and searchable;
- downloads saved under `~/Videos/GopherTube` are recognized as a local
  playlist (because `~/Videos` is scanned).

GopherTube is **not vendored** here, and this plugin is an independent
Rust/QML implementation; thanks to krishnassh for the inspiration and technique.

Other essential projects and credits:

| Project | Role | License |
|---|---|---|
| [Yurzi/nvpaper](https://github.com/Yurzi/nvpaper) | Upstream pure-Rust video-wallpaper renderer this project's bundled `bin/nvpaper` is based on | MIT |
| [waywallen/waywallen](https://github.com/waywallen/waywallen) | Reference Wayland layer-shell client and Vulkan DMA-BUF export approach used by `nvpaper` | MIT |
| [software-mansion/smelter](https://github.com/software-mansion/smelter) (`gpu-video`) | Vendored Vulkan-Video decoder crate in the renderer (`vendor/gpu-video`) | MIT |
| [GhostNaN/mpvpaper](https://github.com/GhostNaN/mpvpaper) | Original video-wallpaper daemon; credited as the optional, user-supplied legacy fallback (not bundled) | GPL-3.0 |
| [Omarchy](https://github.com/basecamp/omarchy) | Desktop shell/plugin platform and OWE wallpaper engine | MIT (project) |

The pure-Rust renderer source and its detailed credits live at
**[mayankmohan1992/videobg-pure](https://github.com/mayankmohan1992/videobg-pure)**.
See also [CREDITS.md](CREDITS.md), [BINARY-PROVENANCE.md](BINARY-PROVENANCE.md)
and [bin/NVpaper-LICENSE](bin/NVpaper-LICENSE) in this repository.

## Requirements

- Omarchy with Quickshell (`omarchy-shell`).
- For **YouTube streaming**: `yt-dlp` and `curl` on `PATH`, network access, a
  Vulkan driver with H.264 video decode (`VK_KHR_video_decode_h264`), and a
  working PipeWire/ALSA audio setup for sound. The bundled `bin/nvpaper` is a
  self-contained stripped x86_64 Linux binary; no libmpv/FFmpeg is needed.
- For **local videos**: Omarchy's OWE (`owe` / `omarchy-theme-bg-set`) is used
  by default.
- Optional legacy fallback (`"streamRenderer": "mpvpaper"`): requires system
  `libmpv` and a user-supplied `bin/mpvpaper` executable; no GPL fallback
  binary is bundled in this repository.
- Prebuilt helper binaries (`bin/videobg`, `bin/youtube`, `bin/stream`) and
  `bin/nvpaper` are included for convenience; source for the helpers is in
  `helper/` and source for `nvpaper` is in the companion renderer repository.

## Installation

Install through the Omarchy plugin marketplace
([plugins.omarchy.org](https://plugins.omarchy.org)) or with Omarchy's plugin
manager:

```sh
omarchy plugin add https://github.com/mayankmohan1992/omarchy-videobg.git --enable
```

Omarchy copies the repository into `~/.config/omarchy/plugins/mayank.videobg/`,
checks `manifest.json`, and keeps prebuilt executables in `bin/`. Omarchy Shell
discovers the plugin from `manifest.json`; reload plugins or restart
`omarchy-shell` if the icon does not appear in the top bar. The icon is in the
right section next to the system tray. Optional keybinding for the picker:

```lua
-- ~/.config/hypr/bindings.lua
o.bind("SUPER + ALT + V", "Video background panel", "omarchy-shell videobg show")
```

For a manual install, copy the repository contents into
`~/.config/omarchy/plugins/mayank.videobg/` and ensure everything in `bin/` is
executable.

## Removal

Disable and remove the plugin with Omarchy's plugin manager:

```sh
omarchy plugin remove mayank.videobg
```

This disables the plugin, stops playback, restores the previous wallpaper, and
removes the plugin checkout (hand-made folders without a git repo are moved to a
timestamped backup). To also erase the plugin's saved state, history, and old
cached downloads:

```sh
rm -rf ~/.config/omarchy/videobg ~/.local/state/omarchy/videobg ~/.cache/videobg
```

On first use the plugin creates:

- config: `~/.config/omarchy/videobg/config.json`
- state: `~/.local/state/omarchy/videobg/state.json`
- history/playlists: `~/.local/state/omarchy/videobg/history.json`,
  `yt-playlists.json`
- runtime cache/URLs/socket: `/run/user/<uid>/videobg-*` (memory-backed)
- logs/pid: `~/.local/state/omarchy/videobg/stream.log`, `stream.pid`

## Using the panel

A filmstrip icon in the top bar is the switch:

- **Left-click** turns the video background on or off (turning it on starts the
  last video again).
- **Middle-click** pauses/resumes the background.
- **Right-click** opens the picker.

A collapsed pill sits on the desktop layer in the bottom-right corner (behind
regular windows) with play/pause, prev/next, title, mute, and power controls.
The picker opens in the Top layer over windows and closes when clicking
outside. Terminal IPC:

```sh
omarchy-shell videobg toggle
omarchy-shell videobg enable
omarchy-shell videobg disable
omarchy-shell videobg show
omarchy-shell videobg pause
omarchy-shell videobg resume
omarchy-shell videobg next
omarchy-shell videobg prev
omarchy-shell videobg play /absolute/path/video.mp4
omarchy-shell videobg status
```

Inside the picker:

- **Search bar:** type to search your remembered links and YouTube live
  results as you type. Paste a YouTube video/playlist URL (or share text
  containing one) to resolve and remember it. `↑`/`↓` select, `Enter` plays,
  `Esc` closes. Search results are resolved with `yt-dlp` and prefetched.
- **Playlist chips:** `All videos`, `Recent links`, local folders/`.m3u`
  playlists, and resolved YouTube playlists. Right-click a saved YouTube
  playlist chip to forget it. Right-click a Recent link to remove it.
- **YouTube videos** stream on selection (no full download). Fresh googlevideo
  URLs can reject requests for a moment; the helper warms URLs with ranged
  requests and forwards the required User-Agent/headers to `nvpaper`. Switching
  videos reuses the running `nvpaper` process via mpv-compatible IPC
  `loadfile`.
- **YouTube playlists** are resolved on paste/click (up to 200 entries) and
  saved for later; auto-advance, prev/next, and loop work across them.
- **Speaker** mutes/unmutes audio (OWE for local files; `nvpaper` IPC for
  YouTube streams). Muted playback opens no audio decoder/device.
- **Power** stops playback completely, restores the wallpaper active before
  video was enabled, clears manual pause, and hides the panel.

`SUPER + ALT + V` (if bound above) or `omarchy-shell videobg show` reopens the
picker after the panel has been disabled.

### Disabling and restoration

When a YouTube stream starts, the plugin suspends Omarchy's still-wallpaper
background layer (`omarchy-shell background setSuspended true`) so `nvpaper`'s
background layer is visible; stopping restores it and the saved wallpaper.
State (enabled, current video, playlist, muted, paused, loop, previous
background) persists across shell restarts.

## Local videos and playlists

The default library folder is `~/.local/share/videobg/library/`. Drop videos
there (or add folders to `directories` in config), then use the rescan button
or reopen the picker.

- Recognized extensions: `*.mp4`, `*.m4v`, `*.mov`, `*.webm`, `*.mkv`, `*.avi`.
- A subfolder becomes a playlist named after it.
- A top-level `.m3u`/`.m3u8` becomes a playlist; relative paths resolve against
  the playlist file.
- `All videos` contains every local video found in configured directories.
- GopherTube downloads in `~/Videos/GopherTube` appear automatically as a
  playlist because `~/Videos` is scanned.

Local playback uses OWE for broad codec/format support (including AV1/VP9/4K
files). The bundled `nvpaper` is H.264/AAC streaming-focused.

## Config

`~/.config/omarchy/videobg/config.json`:

```json
{
  "directories": [
    "/home/you/.local/share/videobg/library",
    "~/Videos",
    "~/Downloads/Video"
  ],
  "muted": true,
  "autoAdvance": true,
  "loopPlaylist": true,
  "youtubeQuality": "720p",
  "cacheRetentionDays": 30,
  "streamCacheMb": 16,
  "streamRenderer": "nvpaper",
  "rendererGpu": "amd"
}
```

- `directories`: local scan roots (depth 2, max 1500 videos) so huge folders
  don't slow the shell.
- `autoAdvance`: play the next playlist item when the current video loops/ends.
- `loopPlaylist`: whether auto-advance wraps.
- `muted` / `loopPlaylist`: initial defaults; panel/state changes persist in
  state.
- `streamRenderer`: `"nvpaper"` (default; bundled pure-Rust renderer) or
  `"mpvpaper"` (optional legacy libmpv fallback if you supply `bin/mpvpaper`
  and system libmpv; useful if a YouTube video has no H.264/AAC formats).
- `rendererGpu`: GPU passed to `nvpaper` via `--gpu`: `"amd"`, `"nvidia"`,
  `"intel"`, `"auto"`, or a DRM render node such as `/dev/dri/renderD128`.
  Default in the helper is `"amd"` (safe decode on hybrid AMD + NVIDIA
  laptops); set `"auto"` or your compositor GPU on other systems.
- `youtubeQuality`: `"360p"`, `"480p"`, `"720p"` (default), `"1080p"`, or
  `"2160p"`. Format selection prefers H.264 (`avc1`) MP4 + AAC (`m4a`) for
  `nvpaper`.
- `cacheRetentionDays` (default 30): old cached downloads under
  `~/.cache/videobg/youtube/` (from older versions; streaming doesn't download
  full files) are pruned periodically. Personal local videos are never touched.
- `streamCacheMb` (default 16, range 8–2048): **optional legacy `mpvpaper`
  fallback only** — libmpv demuxer cache cap. `nvpaper` ignores it and uses
  its own bounded 4 × 2 MiB HTTP block cache per source.

Network access is explicit: searching queries YouTube's results page, pasting
a link fetches its title via YouTube oEmbed, resolving playlists/streams calls
`yt-dlp`, and playback streams direct googlevideo URLs. Local playback and the
collapsed panel are offline.

## How it works

| Path | Role |
|---|---|
| `manifest.json` | Omarchy plugin metadata (`overlay` + `bar-widget`, keepLoaded) |
| `Overlay.qml` | Picker, bar widget/pill, IPC handlers, state, playlist/search flow, streaming lifecycle |
| `BarWidget.qml` | Top-bar filmstrip toggle/middle-click/right-click and status dot |
| `helper/src/main.rs` | Single helper binary dispatched as `videobg`, `youtube`, or `stream` by argv[0] |
| `helper/src/videobg.rs` | State/config commands, local scan, wallpaper save/restore, cleanup |
| `helper/src/youtube.rs` | YouTube search/link/history/playlists/remember/remove/prune via `yt-dlp` + `ytInitialData` |
| `helper/src/stream.rs` | URL resolution/URL cache/prefetch, spawn `nvpaper` (or legacy `mpvpaper`), IPC control, pid/log management |
| `bin/nvpaper` | Bundled pure-Rust streaming renderer (MIT; source: [videobg-pure](https://github.com/mayankmohan1992/videobg-pure)) |
| `bin/stream`, `bin/videobg`, `bin/youtube` | Copies of the compiled Rust helper (plugin validator rejects symlinks) |
| `i18n/en.json` | UI strings |

### Binary provenance

All shipped executables are rebuilt from exact public source commits with a
portable generic `x86-64` baseline and documented in
[BINARY-PROVENANCE.md](BINARY-PROVENANCE.md), with hashes in
[bin/SHA256SUMS](bin/SHA256SUMS):

- `bin/stream`, `bin/videobg`, `bin/youtube` — built from `helper/` in this
  repository using [scripts/build-helper-binaries.sh](scripts/build-helper-binaries.sh)
  (`RUSTFLAGS="-C target-cpu=x86-64" cargo build --release --locked`).
- `bin/nvpaper` — built from the companion
  [videobg-pure](https://github.com/mayankmohan1992/videobg-pure) repository at
  the exact source commit recorded in `BINARY-PROVENANCE.md` (its `BUILDING.md`
  documents the toolchain and hash).

No `mpvpaper` binary is bundled.

### Rebuilding the helpers

```sh
./scripts/build-helper-binaries.sh
```

or manually:

```sh
cd helper
RUSTFLAGS="-C target-cpu=x86-64" cargo build --release --locked
for n in videobg youtube stream; do
  install -m755 target/release/videobg-helper "../bin/$n"
done
```

### Updating the bundled renderer

`bin/nvpaper` is the release binary from the companion
[videobg-pure](https://github.com/mayankmohan1992/videobg-pure) repository
(have a look at its README for build instructions). To update it, replace the
binary atomically while the renderer may be running:

```sh
install -m755 /path/to/new/nvpaper bin/.nvpaper.new
mv -f bin/.nvpaper.new bin/nvpaper
```

## Resource usage

Measured on the reference desktop (Hyprland compositor on NVIDIA RTX 5050,
decode on AMD Raphael iGPU, 1280×720 25 fps YouTube stream, AAC stereo unmuted;
20 s steady-state sample):

| Resource | Usage |
|---|---|
| CPU | **~2.7% of one core** average (~0.23% of 12 logical CPUs), usually 2–3%, steady max 4%; brief ~14% spike on video switch/prefetch |
| Memory | **122–133 MiB RSS** (peak 136 MiB), **52–57 MiB PSS**, ~31–37 MiB private dirty, 0 swap |
| GPU decode (AMD) | decode engine ~2.1% busy, transfer/compute ~0.8%; ~10.3 MiB VRAM + ~3.5–4.9 MiB GTT |
| Network | long-run ~0.28 Mbps (~35 KiB/s: 148 kbit/s video + 129 kbit/s audio); bursty 2 MiB Range blocks |
| Disk | 0 bytes read/written during playback; tiny log writes (~12 KiB/30 s) |
| Process | 1 persistent `nvpaper` process, 8 threads, 52 FDs; helpers are short-lived |

NVIDIA whole-GPU readings include Hyprland, browsers, and other apps; the
renderer presents via `wl_shm` in that environment and does not claim a
meaningful standalone NVIDIA VRAM share. For comparison, the previous
`mpvpaper`/libmpv stack measured roughly 378–463 MiB RSS / 196–255 MiB PSS on
the same machine (details in the renderer repo's `AUDIT.md`). Actual usage
varies with resolution, frame rate, compositor path (DMA-BUF vs wl_shm), audio,
and YouTube bitrate.

## Troubleshooting

- **Audio plays but background is black:** verify `nvpaper` is the current
  binary and check `~/.local/state/omarchy/videobg/stream.log` for
  `presenting via wl_shm`. Hyprland on NVIDIA advertises no NV12 DMA-BUF
  formats; the renderer falls back to `wl_shm` + AVX2 conversion automatically.
  If you see only legacy `exported` logs, update `bin/nvpaper` from
  `videobg-pure`.
- **Search or playback not working:** ensure `yt-dlp` and `curl` are installed
  and on `PATH` (`helper/src/youtube.rs` uses `/usr/bin/yt-dlp` if present).
  Fresh googlevideo URLs can return 403 briefly while warming; the stream
  helper retries. YouTube page changes may require updating `yt-dlp` or the
  `ytInitialData` parser.
- **Video has no H.264/AAC formats:** switch config to
  supply your own `bin/mpvpaper` and system `libmpv` with
  `"streamRenderer": "mpvpaper"`, or choose a different quality/upload.
- **GPU decode issues / wrong GPU:** set `rendererGpu` to `"auto"`,
  `"nvidia"`, or a DRM node such as `/dev/dri/renderD128`; on hybrid systems,
  decoding on the non-compositor GPU isolates decoder faults from the desktop.
- **No sound:** unmute via the speaker button; check
  `pactl list sink-inputs` for `PipeWire ALSA [nvpaper]`. Muted playback opens
  no audio device.
- **Multiple video layers / stray process:** only one `bin/nvpaper` should run;
  check `~/.local/state/omarchy/videobg/stream.pid` and `ps -ef | grep nvpaper`.
  `omarchy-shell videobg disable` stops the stream cleanly.
- **Shell restarts:** saved state resumes YouTube streaming; pause/mute are
  preserved.

## Gotchas handled

- **Local vs streaming engines:** local files use OWE; YouTube streams use
  `nvpaper` (or a user-supplied legacy `mpvpaper` if configured). Switching stops the previous
  engine, suspends/unsuspends Omarchy's background layer, and remaps the panel
  above the desktop click layer so controls stay clickable.
- **Audio lifecycle:** local OWE audio is muted via the OWE stream; stream
  audio is controlled through `nvpaper`'s mpv-compatible IPC. Disabling stops
  the stream so no audio remains.
- **Stream failure:** previous state/background stays active; errors appear in
  the picker.
- **Theme/wallpaper changes while streaming:** if Omarchy's background symlink
  points to a new theme still, it is recorded as the wallpaper to restore later.
- **Search focus:** while open, the picker briefly primes keyboard focus
  (Exclusive → OnDemand) so typing works immediately while clicks outside
  still dismiss it and reach other windows.
- **Security:** filenames, playlist names, YouTube titles/channels, and search
  results are rendered with `Text.PlainText`. Commands use argument arrays
  (never shell interpolation); YouTube URLs/IDs are validated; cache paths use
  validated 11-character IDs; HTTP requests use fixed HTTPS hosts, timeouts,
  size limits, and string caps; `.m3u` parsing is bounded/validated. History is
  capped at 100 links, playlists at 20.

## License

Plugin code (`Overlay.qml`, `BarWidget.qml`, `helper/`, `manifest.json`,
`i18n/`) is released under the **MIT License** — see [LICENSE](LICENSE),
© 2026 Mayank Mohan.

Third-party components retain their own licenses:

- `bin/nvpaper` and the `videobg-pure` renderer — **MIT**; derived from
  Yurzi/nvpaper (MIT), with `gpu-video` from Software Mansion (MIT) and
  Wayland/DMA-BUF references from waywallen (MIT). Full credits in the renderer
  repo and [CREDITS.md](CREDITS.md).
- No GPL fallback binary is bundled. If you add your own `bin/mpvpaper`
  (GhostNaN/mpvpaper, GPL-3.0), that executable and its license are your
  responsibility. GopherTube is an inspiration only and is not bundled.
