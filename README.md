# ytm-rs-android

A native Android music client built with [Frust](https://github.com/frust-rs/frust),
reusing portable logic from [ytm-rs](https://github.com/grapedjuice/ytm-rs).

> **Status: Phase 0 — repository reconnaissance.** No app code exists yet. See
> [`STATUS.md`](STATUS.md) for the live handoff state and
> [`docs/UPSTREAM_AUDIT.md`](docs/UPSTREAM_AUDIT.md) for the upstream audit.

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
crates/         Portable extracted logic (ytm-core, ...), created only when justified
android/        Generated/host Android project as produced by Frust tooling
docs/           Audit, architecture, decisions, build notes, test plan
design/         M3E Canvas export, screenshots, DESIGN_SPEC.md
scripts/        Reproducible helper scripts
upstream/       Read-only reference clones (gitignored)
```

## Getting started

The Frust starter project has been scaffolded at `app/`:

```bash
cd app
frust doctor     # checks the toolchain; currently missing SDK/JDK/cargo-ndk
frust run -d <device-id>   # build, install and launch on Android
cargo run        # desktop preview (needs a Vulkan/Metal adapter)
```

See [`docs/BUILDING.md`](docs/BUILDING.md) for the exact toolchain, pinned
versions, and the current environment gaps. See [`STATUS.md`](STATUS.md) for the
live phase state and [`AGENTS.md`](AGENTS.md) for the working rules.

## License

The project is **GPL-3.0-only**, because it derives from ytm-rs (GPL-3.0-only).
Upstream copyright and attribution are preserved in [`NOTICE.md`](NOTICE.md).
