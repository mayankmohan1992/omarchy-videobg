# Binary provenance (source → shipped binary)

Every executable in `bin/` is built from a public source commit in this
project's repositories with a **portable generic `x86-64` baseline**. No
`mpvpaper`/GPL binary is bundled.

## Recorded builds

| Shipped file | Source repository | Exact source commit | SHA-256 |
|---|---|---|---|
| `bin/nvpaper` | [mayankmohan1992/videobg-pure](https://github.com/mayankmohan1992/videobg-pure) | [`9c5a3c20cbc1b315bbba58e1a6feabf552f3cc11`](https://github.com/mayankmohan1992/videobg-pure/commit/9c5a3c20cbc1b315bbba58e1a6feabf552f3cc11) | `d8b9747bc18ae3c789dc59a1ee9fb2de411ec05989a42fe17c06bfd6c0fa1217` |
| `bin/stream` | [mayankmohan1992/omarchy-videobg](https://github.com/mayankmohan1992/omarchy-videobg) `helper/` | [`fde5c7a2abe6af74dfdf0621a5834c56a04bc35e`](https://github.com/mayankmohan1992/omarchy-videobg/commit/fde5c7a2abe6af74dfdf0621a5834c56a04bc35e) | `efa28cf8bbb2436b0c8c838bb347198ceba6207f1375163110755afe1d9124ae` |
| `bin/videobg` | same as `bin/stream` (one helper binary copied under three names) | `fde5c7a2abe6af74dfdf0621a5834c56a04bc35e` | `efa28cf8bbb2436b0c8c838bb347198ceba6207f1375163110755afe1d9124ae` |
| `bin/youtube` | same as `bin/stream` | `fde5c7a2abe6af74dfdf0621a5834c56a04bc35e` | `efa28cf8bbb2436b0c8c838bb347198ceba6207f1375163110755afe1d9124ae` |

These are the contents of [`bin/SHA256SUMS`](bin/SHA256SUMS); verify a checkout
with:

```sh
sha256sum -c bin/SHA256SUMS
```

## Toolchain and flags

- `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- `cargo 1.99.1 (5f94df478 2026-08-27)`
- Host/target: `x86_64-unknown-linux-gnu`
- `RUSTFLAGS="-C target-cpu=x86-64"` (portable baseline; AVX2 conversion in
  `nvpaper` is runtime-detected and has a scalar fallback)
- Release profile with LTO/strip as committed in each `Cargo.toml`

## Reproduce from source

### Renderer (`bin/nvpaper`)

Source: https://github.com/mayankmohan1992/videobg-pure at commit
`9c5a3c20cbc1b315bbba58e1a6feabf552f3cc11` (see its `BUILDING.md` and
`scripts/build-release.sh`).

```sh
git archive 9c5a3c20cbc1b315bbba58e1a6feabf552f3cc11 \
  --remote=https://github.com/mayankmohan1992/videobg-pure.git | tar -x -C /tmp/nvpaper-src
cd /tmp/nvpaper-src
RUSTFLAGS="-C target-cpu=x86-64" cargo build --release --locked
sha256sum target/release/nvpaper   # d8b9747bc18ae3c789dc59a1ee9fb2de411ec05989a42fe17c06bfd6c0fa1217
```

### Helpers (`bin/stream`, `bin/videobg`, `bin/youtube`)

Source: this repository at commit
`fde5c7a2abe6af74dfdf0621a5834c56a04bc35e` (`helper/`), built with
[`scripts/build-helper-binaries.sh`](scripts/build-helper-binaries.sh).

```sh
git archive fde5c7a2abe6af74dfdf0621a5834c56a04bc35e \
  --remote=https://github.com/mayankmohan1992/omarchy-videobg.git | tar -x -C /tmp/videobg-src
cd /tmp/videobg-src
./scripts/build-helper-binaries.sh
# prints the efa28cf8... hash for bin/videobg, bin/youtube, bin/stream
```

The clean builds above were run from extracted git archives in separate
directories and produced identical SHA-256 hashes. Any source change requires
rebuilding, updating `bin/SHA256SUMS`, this file, and the release commit.

## Optional `mpvpaper` fallback

`bin/mpvpaper` is **not** shipped. If a user chooses the optional legacy
`"streamRenderer": "mpvpaper"` path, they supply their own GhostNaN/mpvpaper
(GPL-3.0) executable and are responsible for its build and license; see
[`CREDITS.md`](CREDITS.md).
