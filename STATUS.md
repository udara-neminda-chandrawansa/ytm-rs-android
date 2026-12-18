# Status

**Phase:** 0 — repository reconnaissance (in progress)
**Updated:** 2026-12-18

## Completed

- Inspected the working directory: empty, not a git repository. Initialized git
  (`main`) without touching any existing files.
- Cloned read-only references into gitignored `upstream/`:
  - `upstream/ytm-rs` at `c6be612f8d112609d61835272cd5d6f148f87767`
    (`v0.4.3-nightly.20261217.2-6-gc6be612`, clean tree, GPL-3.0-only, 140,079
    lines under `src/`).
  - `upstream/frust` at `f5cb205b2f010b75038301ea7d5350675c6f3537` (0.6.9).
- Wrote `docs/UPSTREAM_AUDIT.md` (module-by-module portability audit with evidence).
- Wrote `docs/ANDROID_ARCHITECTURE.md` (proposed crate/process/playback design).
- Wrote `docs/DECISIONS.md` (D-001…D-007) and `docs/BUILDING.md` (toolchain
  inventory and gaps).
- Added `README.md`, `AGENTS.md`, `NOTICE.md`, `LICENSE` (GPL-3.0), `.gitignore`,
  `rust-toolchain.toml`, `design/README.md`.
- Installed the three Android Rust targets.
- Checked M3E Canvas upstream (MIT, browser-only, JSON export, MCP setup command).

## In progress

- Installing `frust-cli` 0.6.9 from crates.io (`cargo install frust-cli
  --version 0.6.9 --locked`).

## Blocked

Android build/install is **not possible** in this environment yet:

- No JDK (`java` absent, no `/usr/lib/jvm`).
- No Android SDK (`ANDROID_HOME`/`ANDROID_SDK_ROOT` unset).
- No NDK (`28.2.13676358` required by Frust 0.6.9).
- No `cargo-ndk`, `adb`, emulator, or physical device.
- `sudo` needs a password; tooling must be installed user-local (plan in
  `docs/BUILDING.md`).

## Commands run

| Command | Result |
|---|---|
| `rustc --version` | 1.100.1 |
| `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android` | pass |
| `cargo install frust-cli --version 0.6.9 --locked` | running |
| `frust doctor` | not run yet |
| `cargo test --locked` (upstream ytm-rs) | not run — needs ALSA/GTK-3/WebKitGTK/xdo/AppIndicator |
| Android build | not attempted — missing SDK/JDK/NDK |

## Next concrete action

1. Finish the `frust-cli` install, run `frust create` to scaffold `app/` with the
   Android platform, and commit the generated project.
2. Install JDK + Android SDK/NDK/`cargo-ndk` user-local (see `docs/BUILDING.md`).
3. Run `frust doctor`, then build/install the unmodified starter on an emulator.
4. Prove the Rust-to-UI data flow (Phase 0 exit criterion).

No features are claimed as working. No device or emulator test has been run.
