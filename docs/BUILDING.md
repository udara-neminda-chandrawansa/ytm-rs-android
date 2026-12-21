# Building

Exact environment notes for this project. Update this file whenever a version is
installed or changed. Nothing here is assumed from memory: each entry records what
was checked and when.

## Host (2026-12-20)

| Item | Value |
|---|---|
| OS | Linux, x86_64 |
| Working dir | `/home/unc/frust` |
| Disk free | ~57 GB on `/` after toolchain install and first build |
| `sudo` | unavailable (password required); toolchain installed under `$HOME/toolchains` |
| Device | physical Lenovo Tab M10 Plus 3rd Gen `TB125FU`, serial `HA1NT3H4`, Android 13 (SDK 33), arm64-v8a, 1200x2000 @ 240 dpi; no emulator/system image |

## Installed toolchain

All paths are user-local. Activate with `source scripts/android-env.sh` before
running `frust` or Gradle.

| Tool | Version / path | Notes |
|---|---|---|
| rustup | 1.29.3 | `rust-toolchain.toml` pins Rust 1.100.0 |
| Rust Android targets | `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android` | installed |
| Frust CLI | 0.6.9 (`~/.cargo/bin/frust`) | `cargo install frust-cli --version 0.6.9 --locked` |
| JDK | Temurin 21.0.13.1+2 LTS (`~/toolchains/jdk-21`) | Adoptium `OpenJDK21U-jdk_x64_linux_hotspot_21.0.13.1_2.tar.gz` (208 MB) |
| Android cmdline-tools | `commandlinetools-linux-17093898_latest` (`~/toolchains/android-sdk/cmdline-tools/latest`) | first run downloads Android CLI 1.1.17205650 |
| platform-tools | 37.0.3 | `adb` 9.1 MB download |
| Platform | `platforms;android-36` | compileSdk/targetSdk 36 (r02) |
| Build tools | `36.0.0` | AGP 9.3.0 |
| NDK | `28.2.13676358` | 2.1 GB unpacked |
| `cargo-ndk` | 4.1.2 (`~/.cargo/bin/cargo-ndk`) | `cargo install cargo-ndk --locked` |
| Gradle | wrapper 9.5.1 (downloaded by wrapper into `~/.gradle`) | AGP 9.3.0 |
| Android SDK packages | **no** `emulator`, **no** system image | user chose device-less development |
| Optional web tools | wasm32 target, wasm-bindgen, wasm-opt not installed | not a target platform; `frust doctor` reports them as warnings |

`frust doctor` in `app/` now reports `[✓]` for Rust toolchain, Mobile Rust targets,
cargo-ndk, Android toolchain, and all platform-package resolution. It still exits
non-zero only because the optional Web `wasm-bindgen CLI` is absent.

## Environment

```bash
source /home/unc/frust/scripts/android-env.sh
```

Sets `JAVA_HOME` (`~/toolchains/jdk-21`), `ANDROID_HOME`/`ANDROID_SDK_ROOT`
(`~/toolchains/android-sdk`), `ANDROID_NDK_HOME`
(`$ANDROID_HOME/ndk/28.2.13676358`), and prepends the JDK, `sdkmanager`, `adb`,
`cargo` bin dirs to `PATH`. This was not added to `~/.bashrc`; source it per shell
or add it there yourself.

## Workspace and portable core (2026-12-20)

- Root `Cargo.toml` is a Cargo workspace with members `app` and
  `crates/ytm-core`; release/dev profiles live in the root manifest and
  `Cargo.lock` is shared and committed.
- `crates/ytm-core` holds extracted portable ytm-rs logic (models, locale,
  anonymous InnerTube transport, fixture-backed search, store traits). It has
  no desktop/UI dependencies.
- Host tests pass from the workspace root:

```bash
cd /home/unc/frust
cargo fmt --all -- --check
cargo test --locked --workspace
```

Totals: `ytm-core` 28 unit + 8 integration tests; `ytm_android` 11 unit tests
(including 3 headless `frust::testing::Tester` search tests using fixture
transports, enabled by the dev-only `frust/test-support` feature); 0 failed.
No test touches a live YouTube endpoint.

- Android workspace checks need the NDK-aware cargo invocation because `ring`
  compiles C code:

```bash
cd /home/unc/frust
source scripts/android-env.sh
cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings
```

Plain `cargo clippy --target aarch64-linux-android` fails on `ring`'s
`aarch64-linux-android-clang` lookup unless NDK `CC_*`/`AR_*` are exported or
`cargo ndk` is used.

- Rebuilding the debug APK from `app/` after workspace conversion succeeds with
  the shared root lockfile (same package/minSdk/targetSdk; see verified builds
  below). `frust build` must run with `app/` as the working directory so
  `app/.cargo/config.toml` (`target-dir = "build/rust"`, Android link flags) is
  picked up.

## Verified builds

### 1. Unmodified starter — debug APK (2026-12-20)

```bash
cd /home/unc/frust/app
source ../scripts/android-env.sh
frust build apk --debug --target-platform android-arm64
```

- Result: **BUILD SUCCESSFUL** (Gradle 14m27s first build; 67 tasks).
- Artifact: `app/build/android/app/outputs/apk/debug/app-debug.apk`
- Size: 23,222,433 bytes (22.1 MB)
- SHA-256: `583129766dd7cb33271fe6a09629c019a6731494495761a4f5db6a146598f893`
- Contents: `lib/arm64-v8a/libytm_android.so` (17,425,496 bytes), `classes.dex`
  (5,435,364 bytes), `AndroidManifest.xml` (5,276 bytes).
- `aapt2 dump badging`: package `dev.ytmrs.ytm_android`, versionCode 1,
  versionName 1.0.0, minSdk 29, targetSdk 36, compileSdk 36, label `Ytm Android`.
  **INTERNET permission is present in the merged APK** (from the `frust-embedding`
  library manifest), although it is not declared in `app/android/app/src/main/AndroidManifest.xml`.
- Not installed or launched: no device/emulator attached. No runtime claim.

### 2. App shell — debug APK (2026-12-20)

Code: Material 3 scaffold + bottom navigation over four screens (Home, Search,
Library, Settings), controlled search text, light/dark theme switch, and pure
`AppState`/`Tab` unit tests (compiled, not executed on host).

```bash
cd /home/unc/frust/app
source ../scripts/android-env.sh
cargo fmt --check
cargo clippy --locked --target aarch64-linux-android --all-targets -- -D warnings
frust build apk --debug --target-platform android-arm64
```

- `cargo fmt --check`: pass.
- `cargo clippy ... -D warnings`: pass, 0 warnings.
- Gradle: **BUILD SUCCESSFUL in 18s** (incremental; 67 tasks, 5 executed).
- Artifact: `app/build/android/app/outputs/apk/debug/app-debug.apk` —
  40,947,113 bytes (39.0 MiB), SHA-256
  `d2062fb7576fd8982f1c930db1cd98113a638c540984676fd6ef5f0ab6272e8b`.
- `lib/arm64-v8a/libytm_android.so` (17,715,456 bytes), `classes.dex`
  (5,435,364 bytes), `AndroidManifest.xml` (5,276 bytes); 127 entries.
- `aapt2 dump badging`: unchanged package/minSdk 29/targetSdk 36, INTERNET
  permission present.
- Note: the zip has a ~17.4 MB gap before `AndroidManifest.xml` and grew from
  22 MB to 41 MB with only ~0.3 MB more native code; not yet investigated.
- Not installed or launched: no device/emulator attached. No runtime claim.

### 3. Anonymous search wired — debug APK (2026-12-20)

Code: `SearchSession` (`UseTask<SearchPage>`) with 300 ms debounce, request
cancellation, continuation paging, retry and lazy app-private `FileStore` over
`ytm-core`'s reqwest/rustls-ring transport; controlled Material 3 search field
with prompt/loading/empty/error/ready states and result rows; explicit
`INTERNET` permission; headless fixture `Tester` tests.

```bash
cd /home/unc/frust
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings

source scripts/android-env.sh
cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings

cd app
source ../scripts/android-env.sh
frust build apk --debug --target-platform android-arm64
```

- Results: fmt **pass**; `cargo test --locked --workspace` **pass** (28+8
  ytm-core, 11 ytm_android, 0 failed); host clippy **pass**, 0 warnings; NDK
  clippy **pass**, 0 warnings.
- Gradle: **BUILD SUCCESSFUL in 11s** (incremental; 67 tasks, 5 executed).
- Artifact: `app/build/android/app/outputs/apk/debug/app-debug.apk` —
  45,150,649 bytes (43.1 MiB), SHA-256
  `e01b8c276a47c0b5a3562e7311970da17c8771b0bdaaea8297f3dc72fa776b92`.
- `lib/arm64-v8a/libytm_android.so` (21,918,992 bytes), `classes.dex`
  (5,435,364 bytes), `AndroidManifest.xml` (5,276 bytes); 127 entries.
- `aapt2 dump badging`: package `dev.ytmrs.ytm_android`, versionCode 1,
  versionName 1.0.0, minSdk 29, targetSdk 36, compileSdk 36; `dump permissions`
  shows `android.permission.INTERNET` explicitly.
- The earlier ~17.4 MB gap before `AndroidManifest.xml` is unchanged; APK growth
  from 40.9 MB is the added reqwest/rustls/network code.
- Not installed or launched: no device/emulator attached. No runtime or live
  network claim.

### 4. Device-gate fixes — debug APK (2026-12-20)

Code: initial theme pinned to `AppState::dark_mode` in `app!` setup
(`app::DEFAULT_DARK_MODE`); `MainActivity` manifest adds
`android:launchMode="singleTop"` and
`screenLayout|smallestScreenSize|density|layoutDirection` to
`android:configChanges` so portrait ↔ landscape does not relaunch the activity
and lose UI state.

```bash
cd /home/unc/frust
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings

source scripts/android-env.sh
cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings

cd app
source ../scripts/android-env.sh
frust build apk --debug --target-platform android-arm64

cd /home/unc/frust
adb -s HA1NT3H4 install -r app/build/android/app/outputs/apk/debug/app-debug.apk
```

- Results: fmt **pass**; tests **pass** (28+8 ytm-core, 11 ytm_android, 0
  failed); host clippy **pass**, 0 warnings; NDK clippy **pass**, 0 warnings.
- Gradle: **BUILD SUCCESSFUL**; APK `app/build/android/app/outputs/apk/debug/app-debug.apk`
  — 45,150,649 bytes, SHA-256
  `c9212b2630cddab4264b2899e3505b1fe2843353f5b0a89c00e896305ab7c5c1`.
  (Theme-only intermediate build before the manifest fix:
  `2167b5d6c11fbf544871adae1155e523b57ee0fb3a8ae670994d826bd666e192`.)
- `adb install -r`: `Success`; cold launch via
  `adb shell am start -W -n dev.ytmrs.ytm_android/.MainActivity`: `Status: ok`,
  `LaunchState: COLD`, `TotalTime: 696`.

### 5. Physical-device gate run (2026-12-20)

Device: `HA1NT3H4` (Lenovo `TB125FU`, Android 13 / SDK 33, arm64-v8a,
1200x2000 @ 240 dpi, system UI dark mode). Commands were run after
`source scripts/android-env.sh`; app package/activity is
`dev.ytmrs.ytm_android/.MainActivity`.

- Theme: fresh launch renders light with `Dark theme` OFF on a system-dark
  device; toggling ON/OFF renders coherent dark/light.
- Input: search focus opens IME; typing updates results; back hides IME;
  content resizes above IME. Background/resume with the field focused re-shows
  the IME (minor observation).
- Search/network: live anonymous searches (`blinding lights`, `daft punk`,
  `queen`) render 20 rows each with metadata; `Load more` appended
  `Somebody To Love`. With Wi-Fi disabled (`Active default network: none`),
  `queen` showed `Search failed for "queen"` / `Network error: could not
  connect to YouTube Music`; after reconnecting Wi-Fi (network 103, ping OK)
  `Retry` recovered to `20 songs for "queen"`.
- Lifecycle: Home → Search tab switch retains query/results; `KEYCODE_HOME`
  then `am start -W` reports `LaunchState: HOT` with state retained. Back at
  root moves the task to the background; relaunch brings it back `HOT` with
  state retained.
- Rotation: `settings put system accelerometer_rotation 0`,
  `settings put system user_rotation 2` → 1200x2000 portrait, then
  `cmd window user-rotation free` → 2000x1200 landscape; same pid/activity,
  query/results retained, logcat shows only
  `finishDrawing of orientation change` (no relaunch).
- Logs: no `FATAL EXCEPTION`, panic, or crash; no
  cookie/authorization/token/googlevideo/visitorData strings in app logs.
  Non-fatal platform `gralloc4` warnings observed on one frame/resume.
- Not run: release build/signing, accessibility audit, large-font overflow,
  artwork/images, nested-screen back, emulator run.

### 6. Playback proof of concept — debug APK (2026-12-20)

Code: platform-neutral playback model in `ytm-core`; Frust `PlaybackSession`
and JNI bridge in `app/src/playback.rs`; Kotlin Media3 `PlaybackService` +
`PlaybackBridge`; Home playback card; bundled synthesized test tones; Media3
1.11.0 dependencies; foreground/notification/wake permissions and Android 13
notification-permission request.

```bash
cd /home/unc/frust
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace

source scripts/android-env.sh
cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings

cd app
source ../scripts/android-env.sh
frust build apk --debug --target-platform android-arm64

cd /home/unc/frust
adb -s HA1NT3H4 install -r app/build/android/app/outputs/apk/debug/app-debug.apk
```

- Results: fmt **pass**; host clippy **pass**, 0 warnings; tests **pass**
  (ytm-core 34 unit + 8 integration, ytm_android 18 unit, 0 failed); NDK
  clippy **pass**, 0 warnings.
- Gradle: **BUILD SUCCESSFUL in 36s** (67 tasks: 5 executed, 62 up-to-date).
- Artifact: `app/build/android/app/outputs/apk/debug/app-debug.apk` —
  45,352,373 bytes, SHA-256
  `33846c77daaa244e698e0b4e784dfd99934ce41f3ac26f2ceda808f2d9d4bacd`.
- Contents: `lib/arm64-v8a/libytm_android.so` 22,111,224 bytes, `classes.dex`
  10,906,836 bytes, `AndroidManifest.xml` 7,876 bytes, and
  `assets/test_tone_{a,b}.wav` 529,244 bytes each.
- `adb install -r`: `Success`; device verification recorded in `STATUS.md`
  (foreground/background playback, lock-screen controls, media keys, audio
  focus loss, rotation/navigation, clean stop, log hygiene). Hardware gaps:
  headset unplug/noisy broadcast and physical headset/Bluetooth buttons not
  exercised.
- The ~17.4 MB gap before `AndroidManifest.xml` is unchanged; the APK grew from
  45.15 MB to 45.35 MB for Media3 + assets + Kotlin service code.

### 7. Anonymous search-result playback — debug APK (2026-12-20)

Code: ytm-rs stream resolver adapted in `crates/ytm-core/src/stream.rs` with
visionOS/IOS_PRODUCER clients and HLS AAC fallback; transport `get_text` /
`probe_range` helpers; `PlaybackSource`/`PlayQueue` model; shared `ApiProvider`;
search rows wired to `PlaybackResolver`; Kotlin `PlaybackService` plays
progressive or HLS sources with per-source user agent; pinned
`androidx.media3:media3-exoplayer-hls:1.11.0`.

Same gate commands as section 6, then rebuild/install the debug APK with
`frust build apk --debug --target-platform android-arm64`.

- Results: fmt **pass**; host clippy **pass**, 0 warnings; tests **pass**
  (ytm-core 40 unit + 8 search integration + 5 stream integration,
  ytm_android 20 unit, 0 failed); NDK clippy **pass**, 0 warnings.
- Gradle: **BUILD SUCCESSFUL in 1m 2s** (67 tasks).
- Artifact: `app/build/android/app/outputs/apk/debug/app-debug.apk` —
  45,542,157 bytes, SHA-256
  `5d2ab805411dfeffbc68cf8afbde00b261991dae4022af063f8b5bda185b7d06`.
- `adb install -r`: `Success`; live anonymous search for `blinding lights` and
  row tap verified real HLS AAC playback, metadata/position/buffered updates,
  notification/background/lock-screen controls, media-key pause/play/seek,
  second-track replacement, and clean Stop. Logcat had no crash/ExoPlayer error
  and zero `googlevideo`/`videoplayback`/`m3u8`/`sig=` strings.
- Not exercised on device: direct progressive WebM/Opus (network applies the
  1 MiB visionOS cutoff, so HLS was used; progressive path covered by fixtures)
  and iOS Producer playback (fixture-only). Network loss during real playback
  not forced.

### 8. Claude UI port — debug APK + desktop preview (2026-12-21)

Code: replaced the baseline Material shell with the Claude prototype modules in
`app/src/ui/` plus `model.rs`, `source.rs`, `state.rs`, `player.rs`; wired the
new search screen to the real `SearchSession`/`PlaybackResolver`, mirrored
`PlaybackSnapshot` in `Player`, and added `SetRepeat`/`SetShuffle` commands
through JNI/Kotlin (`PlaybackBridge`/`PlaybackService`). Rest of the UI uses
the dark ytm-rs palette, custom path icons, generated placeholder art, and
explicit sample/not-connected notices for demo shelves and unimplemented
features.

Same gate commands as section 6, plus the desktop preview:

```bash
cargo run -p ytm_android          # on X11 desktop preview, verified via xwd/ffmpeg screenshots
```

- Results: fmt **pass**; host clippy **pass**, 0 warnings; tests **pass**
  (ytm-core 40 unit + 8 search integration + 5 stream integration,
  ytm_android 14 unit, 0 failed); NDK clippy **pass**, 0 warnings.
- Gradle: **BUILD SUCCESSFUL in 1m 1s** (67 tasks; `compileDebugKotlin`
  compiled updated `PlaybackBridge`/`PlaybackService`).
- Artifact: `app/build/android/app/outputs/apk/debug/app-debug.apk` —
  45,828,013 bytes, SHA-256
  `9940213d36ead603a7a3b531eabf8db9b72603037486cb48aeee0a8cc9291d79`.
- Device: `adb devices` was empty during this milestone and wireless endpoints
  refused connections, so `adb install`/device smoke did **not** run; the
  previous device evidence in section 7 still applies to Media3/search playback
  but not to the new shell or repeat/shuffle controls.
- Desktop preview: `cargo run -p ytm_android` launched a Frust window
  (1333x1000 on display `:0.0`); screenshots and XTest input verified Home,
  Explore, Library, empty Search, live anonymous search for `blinding lights`
  with real result rows, and the song options sheet. Playback is intentionally
  unavailable on non-Android hosts.

### 9. Earlier checks

| Check | Result |
|---|---|
| `frust create app --org dev.ytmrs --project-name ytm_android --description "Native YouTube Music client for Android" --platforms android` | pass — 41 files; `app/android/local.properties` wired to `frust-shell-android-0.6.9` embedding |
| `frust devices` | no devices found |
| Desktop `cargo check` | not attempted — `pkg-config --exists fontconfig` fails on this host |
| `cargo test` on upstream ytm-rs | not run (needs ALSA/GTK-3/WebKitGTK/xdo/AppIndicator) |

## Disk use (measured 2026-12-20)

| Path | Size |
|---|---:|
| `~/toolchains/android-sdk` | 2.7 GB |
| `~/toolchains/jdk-21` (symlink target) | ~330 MB |
| `~/.gradle` | 985 MB |
| `~/.cargo/registry` | 1.4 GB |
| `app/build` | 4.8 GB |
| Free on `/` | 57 GB |

Download archives were deleted after extraction.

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
# Checks (from the repo root)
source /home/unc/frust/scripts/android-env.sh
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings

# Build a debug APK without a device (from app/ so .cargo/config.toml applies)
cd /home/unc/frust/app
source ../scripts/android-env.sh
frust build apk --debug --target-platform android-arm64

# Install/launch on the attached physical device
cd /home/unc/frust
source scripts/android-env.sh
adb -s HA1NT3H4 install -r app/build/android/app/outputs/apk/debug/app-debug.apk
adb -s HA1NT3H4 shell am force-stop dev.ytmrs.ytm_android
adb -s HA1NT3H4 shell am start -W -n dev.ytmrs.ytm_android/.MainActivity
```
