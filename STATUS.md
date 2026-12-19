# Status

**Phase:** 0 → 1 — Android toolchain installed; unmodified starter debug APK builds (no device test possible)
**Updated:** 2026-12-20

## Completed

### Reconnaissance & project skeleton (2026-12-18)
- Git repository on `main`; read-only upstream clones in gitignored `upstream/`
  (`ytm-rs` @ `c6be612`, GPL-3.0-only, 140k LOC; `frust` @ `f5cb205`, 0.6.9).
- `docs/UPSTREAM_AUDIT.md`, `docs/ANDROID_ARCHITECTURE.md`, `docs/DECISIONS.md`
  (D-001…D-007), `docs/BUILDING.md`, `docs/TEST_PLAN.md`, `README.md`, `AGENTS.md`,
  `NOTICE.md`, `LICENSE`, `rust-toolchain.toml`, `design/README.md`.
- Frust project scaffolded at `app/` (crate `ytm_android`, org `dev.ytmrs`, app id
  `dev.ytmrs.ytm_android`, `frust-ui 0.6.9`, `frust-material 0.6.9`).

### Toolchain (2026-12-20, user-local, no emulator)
- Temurin JDK 21.0.13.1+2 (`~/toolchains/jdk-21`).
- Android SDK at `~/toolchains/android-sdk`: cmdline-tools
  (`17093898_latest`), platform-tools 37.0.3, `platforms;android-36`,
  `build-tools;36.0.0`, `ndk;28.2.13676358`.
- `cargo-ndk 4.1.2`. No emulator or system image installed (user decision).
- `scripts/android-env.sh` sets `JAVA_HOME`, `ANDROID_HOME`, `ANDROID_SDK_ROOT`,
  `ANDROID_NDK_HOME`, `PATH` for each shell.
- `frust doctor` in `app/`: all Android checks pass; only optional web tooling
  warnings remain.

### First build (2026-12-20)
- `frust build apk --debug --target-platform android-arm64` on the **unmodified
  starter**: BUILD SUCCESSFUL (Gradle 9.5.1 / AGP 9.3.0, 14m27s first build).
- Artifact: `app/build/android/app/outputs/apk/debug/app-debug.apk` — 22.1 MB,
  arm64-v8a `libytm_android.so`; `aapt2 dump badging` shows `dev.ytmrs.ytm_android`
  1.0.0 (code 1), minSdk 29, targetSdk/compileSdk 36. Merged manifest includes
  `android.permission.INTERNET` (from the Frust embedding library).

## Not done / limitations

- **No device or emulator**: nothing has been installed, launched, or visually
  verified. Build success is compile-time evidence only.
- No M3E Canvas design yet (Phase 2).
- No `crates/ytm-core` extraction or workspace restructuring yet.
- No playback proof of concept; no Media3/MediaSession code.
- Desktop preview (`cargo run`) not attempted: no `fontconfig` via pkg-config and no
  GPU adapter check.
- Upstream ytm-rs tests not run (missing desktop system libraries).
- Sign-in/auth not started. The source manifest doesn't declare `INTERNET`
  explicitly; the merged APK has it, but we should declare it explicitly when
  networking work starts.

## Commands run (2026-12-20)

| Command | Result |
|---|---|
| `cargo install cargo-ndk --locked` | pass — 4.1.2 |
| `sdkmanager --install "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358"` | pass |
| `frust doctor` (in `app/` with env sourced) | Android checks ✓ |
| `frust build apk --debug --target-platform android-arm64` | pass — 22.1 MB APK |
| `aapt2 dump badging app-debug.apk` | package/min/target SDK verified |
| `frust devices` | no devices found |

## Next concrete action

1. Build the Material 3 app shell (Home / Search / Library / Settings navigation,
   theme, placeholder screens and explicit loading/empty/error states) and rebuild
   the debug APK.
2. Add `crates/ytm-core` with typed models and the first pure-Rust data slice, wire
   it into the UI, and add unit tests runnable on the host.
3. When a physical device is attached, run the Frust maturity gate and the
   Rust-to-UI flow on-device, then the Media3 playback proof of concept.
