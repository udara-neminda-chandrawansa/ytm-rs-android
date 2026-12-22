<div align="center">
  <picture>
    <img src="app/assets/logo.png" alt="ytm-rs-android app logo" width="160">
  </picture>
  <h1>ytm-rs-android</h1>
  <p>A native Rust Android music client built with Frust and adapted from ytm-rs.</p>
</div>

[![Setup manual](https://gitmanual.com/udara-neminda-chandrawansa/ytm-rs-android/badge.svg)](https://gitmanual.com/udara-neminda-chandrawansa/ytm-rs-android)
![License](https://img.shields.io/github/license/udara-neminda-chandrawansa/ytm-rs-android)

> [!NOTE]
> This project is independent and is not affiliated with, endorsed by, or
> sponsored by YouTube or Google. It is under active development.

## Screenshots

<div style="display: flex; gap: 6px;">
<img src="screenshots/Screenshot_20261221_190137.jpg" alt="ss1" height="360">
<img src="screenshots/Screenshot_20261221_190414.jpg" alt="ss1" height="360">
<img src="screenshots/Screenshot_20261221_190529.jpg" alt="ss1" height="360">
<img src="screenshots/Screenshot_20261221_190553.jpg" alt="ss1" height="360">
</div>

## Features

- Real YouTube Music Google sign-in via Android WebView, `SAPISIDHASH` request
  signing, cookie rotation, and Keystore-backed session persistence (host-tested
  and APK-built; Android device smoke pending).
- Dynamic mixed catalog search with song/album/artist/playlist filters,
  debounced requests, continuation paging, retry, and app-private caching.
- Dynamic YouTube Music Home and Explore feeds for signed-in or anonymous
  sessions, with mood-chip filtering, catalog/collection navigation,
  continuation paging, and retry.
- Dynamic signed-in Library tabs for playlists, Liked Music, saved songs,
  albums, and subscribed artists, with pagination, retry, and account-epoch
  refresh.
- Real search-result playback through a Rust stream adapter and Android Media3.
- Background playback, MediaSession controls, lock-screen controls, and audio
  focus handling.
- Material-inspired Rust UI with Home, Explore, Search, Library, Now Playing,
  queue controls, and real thumbnail loading with local fallback art.
- Platform-neutral playback and catalog logic isolated in `ytm-core`.
- Typed errors and fixture-backed tests that do not require live endpoints.

## Quick start

Prerequisites:

- Rust 1.100.0 with the `aarch64-linux-android` target
- Temurin JDK 21
- Android SDK platform 36, build tools 36.0.0, and NDK 28.2.13676358
- Frust CLI 0.6.9 and `cargo-ndk` 4.1.2

The repository includes a user-local Android environment script:

```bash
source scripts/android-env.sh
```

Run the host test suite and desktop preview:

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo run -p ytm_android
```

Build and install the arm64 debug APK:

```bash
cd app
source ../scripts/android-env.sh
frust build apk --debug --target-platform android-arm64
adb install -r build/android/app/outputs/apk/debug/app-debug.apk
```

For exact toolchain setup and environment gaps, see [Building](docs/BUILDING.md).
Desktop playback is unavailable; use a physical or emulated Android device for
Media3 playback verification.

## Current status

The anonymous search and Media3 playback paths have passed host and
physical-device checks. The Claude-designed shell has been desktop-previewed,
but its latest Android UI and repeat/shuffle controls still await another
physical-device smoke run.

See [STATUS.md](STATUS.md) for verified commands and runtime results, and
[TEST_PLAN.md](docs/TEST_PLAN.md) for completed and pending quality gates.

## Architecture

```mermaid
flowchart LR
    UI["Frust app<br/>Navigation, search, player"] --> CORE["ytm-core<br/>Catalog, stream, playback contracts"]
    CORE --> JNI["Rust playback adapter<br/>JNI"]
    JNI --> ANDROID["Kotlin MediaSessionService<br/>Media3 / ExoPlayer"]
```

The repository layout is:

```text
app/             Frust UI and Android integration
crates/ytm-core/ Platform-neutral catalog and playback logic
docs/            Audits, architecture, build notes, and test plan
design/          M3E design inputs and export location
scripts/         Environment and asset helpers
upstream/        Read-only upstream reference clones
```

See [ANDROID_ARCHITECTURE.md](docs/ANDROID_ARCHITECTURE.md) for crate boundaries,
state flow, playback contracts, and platform rules.

## Development checks

Run from the workspace root:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Use the quality gates documented in [TEST_PLAN.md](docs/TEST_PLAN.md). Fixture
tests never make ordinary live YouTube requests. Stream URLs and credentials
must not be printed or committed.

## Known limitations

- The M3E Canvas design export and screenshots are not yet present.
- The latest Claude UI shell needs Android device smoke testing.
- Lyrics, downloads, radio, queue insertion, library editing/unliking/removal,
  and Listen Together contain placeholders rather than connected implementations.
- Release signing is not configured in this repository.

## Contributing

This repository uses workspace-specific agent and implementation rules in
[AGENTS.md](AGENTS.md). Before changing code, read the architecture, upstream
audit, and building notes.

## License

This project is [GPL-3.0-only](LICENSE) because it derives from
[ytm-rs](https://github.com/grapedjuice/ytm-rs), also GPL-3.0-only. Upstream
copyright and attribution are preserved in [NOTICE.md](NOTICE.md).
