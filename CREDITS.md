# Credits, inspiration & third-party notices

## Inspiration: GopherTube

- **Repository:** [krishnassh/gophertube](https://github.com/krishnassh/gophertube)
- **Author:** krishnassh and contributors
- **Role:** The inspiration and technique reference for this plugin's YouTube
  integration.

GopherTube is a lightweight terminal YouTube front-end that works without a
YouTube Data API key. This plugin follows the same approach in its Rust helper
and QML picker:

1. Search results and metadata come from scraping YouTube's results page
   (`ytInitialData`), not the official API.
2. Playlists and direct A/V streams are resolved on demand with `yt-dlp`.
3. History / recent links are stored locally and searched while typing.
4. GopherTube downloads saved under `~/Videos/GopherTube` are picked up as a
   local playlist (because `~/Videos` is scanned).

GopherTube is **not vendored** in this repository and no GopherTube source
files are included. The implementation here was written independently for
Omarchy and QML/Quickshell. Credit and thanks to krishnassh for the original
inspiration and technique.

## Bundled pure-Rust renderer (`bin/nvpaper` / videobg-pure)

- **Project:** [mayankmohan1992/videobg-pure](https://github.com/mayankmohan1992/videobg-pure)
- **License:** MIT (see `bin/NVpaper-LICENSE` and the renderer repo's `LICENSE`)

`nvpaper` is built on several open-source projects:

| Project | Repository | License | Contribution |
|---|---|---|---|
| **nvpaper** | [Yurzi/nvpaper](https://github.com/Yurzi/nvpaper) | MIT | Upstream pure-Rust video wallpaper renderer: layer-shell Wayland client, Vulkan-Video H.264 decode, `gpu-video` fork, initial safety model |
| **waywallen** | [waywallen/waywallen](https://github.com/waywallen/waywallen) | MIT | Reference `zwlr_layer_shell_v1` client and Vulkan DMA-BUF export approach used by upstream `nvpaper` |
| **gpu-video / Smelter** | [software-mansion/smelter](https://github.com/software-mansion/smelter) | MIT | Vendored `gpu-video` 0.4.0 Vulkan-Video decoder crate, patched with DMA-BUF export and a pure-Rust Vulkan allocator |
| **mpvpaper** | [GhostNaN/mpvpaper](https://github.com/GhostNaN/mpvpaper) | GPL-3.0 | Original video-wallpaper daemon; bundled as `bin/mpvpaper` legacy fallback |

`videobg-pure` adds HTTP Range streaming with prefetch, lazy progressive and
fragmented/DASH MP4 demuxing, Symphonia AAC audio via ALSA/PipeWire,
mpv-compatible IPC, pause/hot-`loadfile`, Wayland buffer lifecycle fixes,
`wl_shm` + AVX2 fallback for compositors without NV12 DMA-BUF, and
`HOST_CACHED` readback tuning. See the renderer repository's `README.md`,
`CREDITS.md`, and `AUDIT.md` for full details.

## Bundled legacy fallback (`bin/mpvpaper`)

- **Repository:** [GhostNaN/mpvpaper](https://github.com/GhostNaN/mpvpaper)
- **License:** GPL-3.0 — full text included at
  [`bin/MPVPAPER-LICENSE`](bin/MPVPAPER-LICENSE).
- **Role:** optional legacy libmpv renderer selected with
  `"streamRenderer": "mpvpaper"` in config. The default renderer is `nvpaper`.

`bin/mpvpaper` is a prebuilt binary of mpvpaper (with the local rendering
swaps/workaround described in the plugin history). Because GPL-3.0 applies to
this binary, redistributors must comply with GPL-3.0 and make the corresponding
source available from the upstream repository (including any local
modifications). If you only distribute the default pure-Rust setup, you may
remove `bin/mpvpaper`; `nvpaper` does not use it.

## Platform

- **[Omarchy](https://github.com/basecamp/omarchy)** / Omarchy Shell — desktop
  shell, plugin API (Quickshell), OWE wallpaper engine, theme background tools.
  This plugin is an independent community plugin, not an official Omarchy
  component.

## Rust crates & external tools

- Helper binary (`helper/`): `serde_json`, `libc`; standard Rust library.
- Runtime CLIs used by design: `yt-dlp` (URL/playlist resolution), `curl`
  (URL warming/link metadata fallback), `omarchy-shell` (background suspension
  and theme background restore), OWE (`owe` / `omarchy-theme-bg-set`) for local
  video playback, PipeWire/ALSA for audio.
- Renderer dependencies are listed in the `videobg-pure` repo's `Cargo.toml`
  and `Cargo.lock` (Wayland/Wayland protocols, `ureq`/`rustls`, Symphonia,
  ALSA, ash, mp4, matroska-demuxer, rustix, etc.).

## License summary

| Component | License | Where |
|---|---|---|
| This Omarchy plugin (QML, helper source, manifest) | MIT | [LICENSE](LICENSE) |
| `bin/nvpaper` / videobg-pure | MIT (upstream nvpaper MIT; gpu-video MIT) | [bin/NVpaper-LICENSE](bin/NVpaper-LICENSE) |
| `bin/mpvpaper` | GPL-3.0 | [bin/MPVPAPER-LICENSE](bin/MPVPAPER-LICENSE) |
| GopherTube | (inspiration/reference only; not vendored) | https://github.com/krishnassh/gophertube |
