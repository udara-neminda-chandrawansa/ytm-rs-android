# ytm-rs-android

A native Android music client built with [Frust](https://github.com/frust-rs/frust),
reusing portable logic from [ytm-rs](https://github.com/grapedjuice/ytm-rs).

> **Status: Phase 1 — anonymous catalog search wired into the Material 3 shell
> and headlessly host-tested; debug APK builds.** Nothing has been run on a
> device or emulator yet. See [`STATUS.md`](STATUS.md) for the live handoff
> state and [`docs/UPSTREAM_AUDIT.md`](docs/UPSTREAM_AUDIT.md) for the upstream
> audit.

## What this is

- A separate repository from ytm-rs; upstream is never modified in place.
- Rust-first: Frust renders the UI, a portable `ytm-core` crate owns application
  logic, and Android-specific playback lives in an Android media service behind a
  small adapter.
- A deliberately small MVP: browse/search, play, background playback with media
  controls, queue, lyrics, safe sign-in.

## What this is not

- Not an official YouTube/Google client and not affiliated with them.
- Not a copy of the ytm-rs desktop UI or its desktop-only integrations.
- Not a redistribution of protected content or a DRM/authentication bypass.

## Layout

```
app/            Frust application (UI, navigation, theme, state)
  android/      Generated Android Gradle project built by Frust tooling
crates/         Portable extracted logic (ytm-core, ...), created only when justified
docs/           Audit, architecture, decisions, build notes, test plan
design/         M3E Canvas export, screenshots, DESIGN_SPEC.md
scripts/        Reproducible helper scripts
upstream/       Read-only reference clones (gitignored)
```

## Getting started

The Frust starter project has been scaffolded at `app/`:

```bash
source scripts/android-env.sh   # user-local JDK 21 + Android SDK + NDK
cd app
frust doctor                    # Android checks pass; optional web tools warn
frust build apk --debug --target-platform android-arm64
frust run --debug -d <device-id>   # build, install and launch on a device
cargo run                       # desktop preview (needs a Vulkan/Metal adapter)
```

See [`docs/BUILDING.md`](docs/BUILDING.md) for the exact toolchain, pinned
versions, and the current environment gaps. See [`STATUS.md`](STATUS.md) for the
live phase state and [`AGENTS.md`](AGENTS.md) for the working rules.

## License

The project is **GPL-3.0-only**, because it derives from ytm-rs (GPL-3.0-only).
Upstream copyright and attribution are preserved in [`NOTICE.md`](NOTICE.md).
