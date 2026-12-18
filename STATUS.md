# Status

**Phase:** 0 — repository reconnaissance (scaffold complete; Android build gate blocked on missing SDK/JDK)
**Updated:** 2026-12-18

## Completed

- Initialized git repository on `main`. Working directory was empty; no existing work
  was overwritten.
- Read-only references cloned into gitignored `upstream/`:
  - `upstream/ytm-rs` at `c6be612f8d112609d61835272cd5d6f148f87767`
    (`v0.4.3-nightly.20261217.2-6-gc6be612`, clean, GPL-3.0-only, 140,079 lines
    under `src/`).
  - `upstream/frust` at `f5cb205b2f010b75038301ea7d5350675c6f3537` (Frust 0.6.9).
- Wrote `docs/UPSTREAM_AUDIT.md` — module-by-module portability audit with evidence.
- Wrote `docs/ANDROID_ARCHITECTURE.md` — proposed process/crate/playback/auth design,
  plus plugin candidates verified in the Frust 0.6.9 source.
- Wrote `docs/DECISIONS.md` (D-001…D-007), `docs/BUILDING.md`,
  `docs/TEST_PLAN.md`, `README.md`, `AGENTS.md`, `NOTICE.md`, `LICENSE`
  (GPL-3.0-only), `.gitignore`, `rust-toolchain.toml`, `design/README.md`.
- Installed Frust CLI 0.6.9 (`cargo install frust-cli --version 0.6.9 --locked`,
  took 4m06s).
- Installed Rust Android targets: `aarch64-linux-android`, `armv7-linux-androideabi`,
  `x86_64-linux-android` (Rust toolchain pinned to 1.100.0 via `rust-toolchain.toml`).
- Scaffolded the Frust project at `app/`:
  - `app/Cargo.toml` — `frust = { package = "frust-ui", version = "0.6.9" }`,
    `frust-material = "0.6.9"`, `log = "0.4"`.
  - `app/Cargo.lock` — committed.
  - `app/frust.toml` — app name `ytm_android`, org `dev.ytmrs`, Android identifier
    `dev.ytmrs.ytm_android`, version `1.0.0` / build `1`.
  - `app/android/` — Gradle project (wrapper, manifest, MainActivity.kt, resources).
  - `app/src/lib.rs` — generated Material 3 counter (unmodified starter).
  - `app/assets/logo.png` — generated placeholder icon.
  - `app/android/local.properties` — written by `frust create`, gitignored; points at
    `frust-shell-android-0.6.9/platform/android/frust-embedding` in the cargo cache.
- `frust doctor` (run in `app/`): Rust toolchain, mobile Rust targets, `frust.toml
  [web]`, browser host page, Android embedding resolution all pass.

## Not done / blocked

- **Android build, install, launch: blocked.** `frust doctor` reports:
  - `[✗] cargo-ndk` — not installed (`cargo install cargo-ndk`).
  - `[✗] Android toolchain` — no SDK (`ANDROID_HOME` unset), no `adb`.
  - No JDK (`java` absent, no `/usr/lib/jvm`); no NDK `28.2.13676358`.
  - `[!]` optional web tools absent (wasm32 target, wasm-bindgen, wasm-opt) — ignored,
    not a target platform.
  - `[!]` `cargo-packager` absent — only needed for desktop installers.
- No emulator or physical device (`frust devices`: "No devices found").
- `sudo` requires a password; toolchains must be installed user-local (plan in
  `docs/BUILDING.md`).
- Desktop `cargo check` not attempted: `fontconfig` is not available via `pkg-config`
  on this host, and no GPU adapter check was made.
- Phase 0 exit criteria not yet met: no Android hello-world build, no Rust-to-UI
  data flow on a device, no playback proof of concept.
- Phase 2 (M3E Canvas design) not started. `sign-in` auth not started.
- Generated `AndroidManifest.xml` currently has **no `INTERNET` permission** — add
  it when the network milestone starts.

## Commands run

| Command | Result |
|---|---|
| `rustc --version` | 1.100.1 (prior to pin); pinned 1.100.0 toolchain available |
| `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android` | pass |
| `cargo install frust-cli --version 0.6.9 --locked` | pass (4m06s) |
| `frust --version` | `frust 0.6.9` |
| `frust create app --org dev.ytmrs --project-name ytm_android --description "Native YouTube Music client for Android" --platforms android` | pass — 41 files, Android embedding wired |
| `frust doctor` (in `app/`) | Rust OK; cargo-ndk ✗; Android toolchain ✗ |
| `frust devices` | no devices found |
| `cargo test --locked` (upstream ytm-rs) | not run — needs ALSA/GTK-3/WebKitGTK/xdo/AppIndicator |
| Android build | not attempted — missing SDK/JDK/NDK |

## Next concrete action

1. Install user-local JDK 17+, Android SDK + platform/build-tools, NDK
   `28.2.13676358`, and `cargo-ndk` (see `docs/BUILDING.md`), set `JAVA_HOME` /
   `ANDROID_HOME`.
2. Provision an emulator (or connect a device), run `frust doctor` to a clean pass,
   then `frust run -d <id>` for the unmodified `app/` starter — Phase 0 exit.
3. Add a small Rust function and render its result in the starter UI to prove the
   Rust-to-UI data flow; record screenshot/log evidence in `STATUS.md`.
4. Decide the workspace layout for `crates/ytm-core` (Phase 1) — currently `app/` is
   a standalone Cargo package with its own lockfile; integrating shared crates
   requires a deliberate workspace decision.
