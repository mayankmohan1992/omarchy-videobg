# Video Background (`mayank.videobg`)

A lightweight desktop video/playlist background for Omarchy with a small
control panel in the bottom-right corner of the desktop.

- **Local videos** play through **OWE** (Omarchy's wallpaper engine, already
  installed): hardware-decoded once for all monitors, paused under fullscreen
  windows, integrated with the lock screen and theme switches.
- **YouTube videos and playlists** stream directly as the background through a
  bundled **mpvpaper** renderer (libmpv) fed by mpv's yt-dlp hook. Nothing is
  downloaded before playback; the stream starts as soon as yt-dlp resolves the
  stream URLs, and mpvpaper's hardware decode + auto-pause on fullscreen keep
  it light.
- YouTube search/playlist metadata follows the technology behind
  [GopherTube](https://github.com/krishnassh/gophertube): scrape YouTube's
  results page (`ytInitialData`, no API key), use `yt-dlp` to resolve
  playlists/streams, and play with mpv/libmpv.

`bin/mpvpaper` is bundled (built from [GhostNaN/mpvpaper](https://github.com/GhostNaN/mpvpaper),
GPLv3; license in `bin/MPVPAPER-LICENSE`) so no system package or sudo install
is needed.

The three helpers (`bin/videobg`, `bin/youtube`, `bin/stream`) are the same
small Rust binary (source in `helper/`) installed under three names and
dispatched by the name it is invoked as (the plugin validator rejects
symlinks). They keep the shell responsive: a status poll costs under a
millisecond instead of ~50 ms of Python startup, and launch uses a few MB
instead of 20–37 MB per transient process. To rebuild after editing
`helper/src/`: `cd helper && cargo build --release && for n in videobg youtube stream; do cp target/release/videobg-helper ../bin/$n; done`.

## Using the panel

A filmstrip icon in the top bar (right section, next to the tray) is the
on/off switch: **left-click** turns the video background on or off (turning it
on starts the last video again), **middle-click** pauses/resumes, **right-click**
opens the picker. It turns the accent colour while video is on. Right-click a
saved YouTube playlist chip in the picker to forget it. The collapsed pill sits on the desktop
layer in the bottom-right corner, so it stays behind windows like a desktop
widget. Its picker opens in the Top layer over windows (also from
`SUPER + ALT + V`), and clicking outside closes it. From a terminal:
`omarchy-shell videobg toggle` / `enable` / `disable` / `show`.

- **Play/pause** toggles playback (or opens the picker when no video is chosen).
- **Previous / next** step through the active playlist.
- **Title** opens the picker. Inside the picker:
  - **Search bar**: type to get suggestions from your remembered links and
    proactive YouTube search results as you type. Paste any YouTube video or
    playlist link (Ctrl+V or the paste button) to resolve and remember it;
    share text that contains a YouTube link is recognized too.
    `↑`/`↓` choose a result, `Enter` plays/opens it, `Esc` closes the picker.
  - **Playlist chips**: `All videos`, `Recent links`, local folder/`.m3u`
    playlists, and resolved YouTube playlists.
  - **Recent links** lists pasted/played YouTube links. Right-click a link to
    forget it. Pasted links are remembered in
    `~/.local/state/omarchy/videobg/history.json` and appear as suggestions
    when you type matching words, video ids or URLs later.
  - **YouTube videos** stream on selection (no full download first). If the
    panel was open it shows “Starting YouTube stream…”, then collapses once
    playback starts. Later plays also stream.
  - **Fast start**: stream URLs are resolved with `yt-dlp` and cached briefly
    in the runtime directory (`/run/user/...`, memory-backed, never on permanent
    storage). The plugin prefetches the visible search results/links and the
    neighbours of the active playlist in the background, the row under the
    pointer (after a short hover), and pasted links, so a click usually starts
    in well under a second. Fresh stream URLs answer HTTP 403 for a second or
    two while YouTube warms them up; the helper polls each URL (video and audio
    in parallel) until it is accepted, and forwards `yt-dlp`'s HTTP headers to
    mpv, so a cold click waits out that warm-up instead of failing or
    re-resolving from scratch. A cold, non-prefetched switch takes roughly 4–6s
    instead of ~10s. The active stream switches via mpv IPC without recreating
    the background surface.
  - **YouTube playlists** are resolved on paste/click (up to 200 entries),
    saved in `~/.local/state/omarchy/videobg/yt-playlists.json`, and become
    playlist chips. Auto-advance and prev/next work through them like local
    playlists (switching via mpv IPC without recreating the background).
  - Header buttons: loop playlist, rescan local library, open library folder,
    close picker.
- **Speaker** mutes/unmutes audio (OWE's stream for local files; mpv IPC for
  YouTube streams). Muted by default.
- **Power** turns video backgrounds off completely: stops the stream/player,
  restores the wallpaper that was active before the first video, clears manual
  pause and hides the panel.

## Local videos and playlists

The library folder is `~/.local/share/videobg/library/`. Drop video files
there (or add folders to the config below), then press rescan or reopen the
picker.

- `*.mp4`, `*.m4v`, `*.mov`, `*.webm`, `*.mkv`, `*.avi` files are picked up.
- A subfolder becomes a playlist named after it.
- A top-level `.m3u` / `.m3u8` becomes a playlist; relative entries resolve
  against the playlist file.
- `All videos` contains every local video found in the configured directories.
- GopherTube downloads saved under `~/Videos/GopherTube` show up as a playlist
  automatically because `~/Videos` is scanned.

## Config

`~/.config/omarchy/videobg/config.json` (created on first load):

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
  "streamCacheMb": 16
}
```

- `directories` is read on every local scan; scanning is capped (depth 2,
  1500 videos) so huge folders do not slow the shell down.
- `autoAdvance` is live: when on, the next video in the playlist plays when the
  current video loops.
- `muted` and `loopPlaylist` are initial defaults; panel toggles persist in
  the plugin's state. `loopPlaylist` controls whether auto-advance wraps.
- `youtubeQuality`: `"360p"`, `"480p"`, `"720p"` (default),
  `"1080p"`, or `"2160p"` — used for the streaming format. Streams prefer
  H.264/MP4 + AAC for hardware decode. Resolution time is roughly the same
  across these heights (the `android_vr` client is faster but only offers
  combined 360p; the default client is used for quality).
- `streamCacheMb` (default `16`, range 8–2048): mpv demuxer cache cap for the
  streaming background (`--demuxer-max-bytes`); the back-cache gets a quarter
  of it. Measured PSS on a 720p stream: 64→424 MB, 16→378 MB, 8→370 MB, 4→366 MB.
  Default trades ~46 MB less resident memory for ~20–40 s of buffered video at
  720p; set `8` if you want ~8 MB more back and have a solid link, or `64` on
  a flaky connection.
- `cacheRetentionDays` (default `30`): our YouTube cache is pruned at startup
  and once a day. Any file under `~/.cache/videobg/youtube/` whose video was
  not played in that many days (based on last-played time in history, or file
  time if never played) is deleted automatically. New YouTube playback does
  not download full videos, so only old cached files from earlier versions
  remain to be reclaimed; your personal local videos are never touched.

Network access is explicit: searching queries YouTube's results page, pasting
a link fetches its title via YouTube oEmbed, resolving a playlist calls
yt-dlp, and playback resolves direct stream URLs with yt-dlp (prefetched in
the background for visible results/links and the next playlist item), checks
them with a small ranged request, and hands them and their HTTP headers to
mpv. Local playback and the collapsed panel are fully offline.

## Re-enabling after turning it off

The panel hides itself when disabled. Bring it back with `SUPER + ALT + V`
(opens the picker; choose a video to start it), or from a terminal:

```bash
omarchy-shell videobg show     # open the picker, no autoplay
omarchy-shell videobg enable   # enable and play saved/first video
```

Other IPC commands: `disable`, `toggle`, `next`, `prev`, `pause`, `resume`,
`play <absolute-path>`, `status`.

The keybinding is added to `~/.config/hypr/bindings.lua`:

```lua
o.bind("SUPER + ALT + V", "Video background panel", "omarchy-shell videobg show")
```

## Gotchas handled

- **Streaming vs local engines**: local files use OWE; YouTube streams use
  mpvpaper on the background layer. Switching between them stops the previous
  renderer, suspends/unsuspends Omarchy's shell background as needed, and
  remaps the panel so controls stay clickable above the desktop click layer.
- **Audio**: local OWE audio is muted via the OWE stream; stream audio is muted
  through mpv IPC. Disabling stops the stream so no audio is left behind.
- **Stream failure**: the previous state/background stays active shown as the
  normal wallpaper, and an error appears in the picker.
- **Theme/wallpaper changes while streaming**: the stream status reports the
  current background symlink; if it points to a new still from a theme switch,
  it is recorded as the wallpaper to restore later.
- **Disabling**: the power button stops mpvpaper/OWE, unsuspends the shell
  background, and restores the saved wallpaper. Disabling or removing the
  plugin itself runs the cleanup helper, which also stops the stream renderer
  before restoring the normal wallpaper.
- **Shell restarts**: enabled state, video, playlist, mute/pause and previous
  wallpaper persist in `~/.local/state/omarchy/videobg/state.json`. A YouTube
  video resumes streaming, preserving pause/mute state.
- **Search input focus**: while open, the picker primes keyboard focus briefly
  (Exclusive → OnDemand) so typing works immediately while clicks outside
  still dismiss it and reach other windows.
- **Security**: local filenames, playlist names, YouTube titles/channels and
  search results are always drawn with `Text.PlainText`. Commands use argument
  arrays (never shell interpolation); YouTube URLs/ids are validated; cache
  paths are derived from validated 11-character ids; HTTP requests use fixed
  HTTPS hosts, timeouts, size limits and string caps; `.m3u` parsing is
  bounded and validated. History is capped at 100 links, playlists at 20.
