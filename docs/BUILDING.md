# Building

Exact environment notes for this project. Update this file whenever a version is
installed or changed. Nothing here is assumed from memory: each entry records what
was checked and when.

## Host inspected (2026-12-18)

| Item | Value |
|---|---|
| OS | Linux, x86_64 |
| Working dir | `/home/unc/frust` (not a git repo until this phase) |
| Disk free | ~59 GB on `/` |
| `sudo` | unavailable (password required); install tooling under `$HOME` or project-local |
| Network | reachable: GitHub, crates.io, frust.dev |

## Installed

| Tool | Version | Notes |
|---|---|---|
| rustup | 1.29.3 | |
| rustc / cargo | 1.100.1 (2026-11-25) | `rust-toolchain.toml` pins 1.100.0, matching Frust 0.6.9; rustup will fetch it on first build |
| Rust Android targets | `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android` | added with `rustup target add` |
| Frust CLI | 0.6.9 (crates.io) | installed with `cargo install frust-cli --version 0.6.9 --locked` (4m06s); binary at `~/.cargo/bin/frust` |

## Missing (blocks Android build)

Frust's `docs/development/build-and-environment.md` requires all of these for
`frust run`/`build` on Android:

| Tool | Required | Status |
|---|---|---|
| JDK | 17+ on `JAVA_HOME` | **missing** — no `java` on PATH, no `/usr/lib/jvm` |
| Android SDK | `ANDROID_HOME`/`ANDROID_SDK_ROOT` with platform/build-tools | **missing** — env unset, no SDK found |
| Android NDK | `28.2.13676358` under the SDK (override: `FRUST_ANDROID_NDK_VERSION`) | **missing** |
| `cargo-ndk` | any current version | **missing** |
| `adb` / emulator / device | platform-tools + AVD or USB device | **missing** |
| Gradle | generated wrapper is expected; no system Gradle required | not checked (no SDK) |

`frust doctor` is the authoritative check once the SDK/JDK exist.

## Install plan (no sudo)

Because `sudo` is unavailable, use user-local installs:

1. **JDK 17+** — download a Temurin 17/21 tarball into `$HOME/toolchains/jdk`,
   then `export JAVA_HOME=$HOME/toolchains/jdk`.
2. **Android command-line tools** — download `commandlinetools-linux-*.zip` into
   `$HOME/toolchains/android-sdk/cmdline-tools/latest`, then
   `export ANDROID_HOME=$HOME/toolchains/android-sdk`.
3. **SDK packages** —
   `sdkmanager "platform-tools" "platforms;android-35" "build-tools;35.0.0" "ndk;28.2.13676358"`.
4. **cargo-ndk** — `cargo install cargo-ndk --locked`.
5. **Emulator** (optional but required for device tests) —
   `sdkmanager "emulator" "system-images;android-35;google_apis;x86_64"`, then
   `avdmanager create avd`.

These downloads are several GB; they were not performed in this phase. Record the
result here when they are.

## Reference clones

`upstream/` is gitignored and holds read-only references:

```bash
git clone https://github.com/grapedjuice/ytm-rs.git upstream/ytm-rs
git clone --depth 1 https://github.com/frust-rs/frust.git upstream/frust
```

Pinned ytm-rs commit: `c6be612f8d112609d61835272cd5d6f148f87767` (see
`docs/UPSTREAM_AUDIT.md`).

## Commands

```bash
# Scaffold the app (from the repository root; writes into app/)
frust create app --org dev.ytmrs --project-name ytm-rs-android \
  --description "Native YouTube Music client for Android" --platforms android

# Desktop preview / Android run (after SDK/JDK exist)
cargo run
frust run -d <device>

# Checks
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Verified so far

| Check | Result |
|---|---|
| `cargo --version` | pass (1.100.1) |
| `rustup target add …` | pass |
| `cargo install frust-cli --version 0.6.9` | in progress at time of writing |
| `frust create app --org dev.ytmrs --project-name ytm_android --description "Native YouTube Music client for Android" --platforms android` | pass — 41 files; `app/android/local.properties` wired to `frust-shell-android-0.6.9` embedding |
| `frust doctor` (in `app/`) | Rust toolchain ✓, mobile Rust targets ✓, Android embedding ✓, `frust.toml [web]` ✓; `cargo-ndk` ✗, Android toolchain ✗; optional web/cargo-packager `[!]` |
| `frust devices` | no devices found |
| Android build | not possible (no JDK/SDK/NDK) |
| Desktop `cargo check` | not attempted — `pkg-config --exists fontconfig` fails on this host |
| `cargo test` on upstream ytm-rs | not run (needs ALSA/GTK-3/WebKitGTK/xdo/AppIndicator) |
