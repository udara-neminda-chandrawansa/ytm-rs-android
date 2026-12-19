# Status

**Phase:** 1 — workspace + `ytm-core` anonymous search extracted and host-tested; app shell builds (no device test possible)
**Updated:** 2026-12-20

## Completed

### Phase 0: reconnaissance, toolchain, and first build (2026-12-18 → 2026-12-20)
- Git repository on `main`; read-only upstream clones in gitignored `upstream/`
  (`ytm-rs` @ `c6be612`, GPL-3.0-only, 140k LOC; `frust` @ `f5cb205`, 0.6.9).
- `docs/UPSTREAM_AUDIT.md`, `docs/ANDROID_ARCHITECTURE.md`, `docs/DECISIONS.md`
  (D-001…D-007), `docs/BUILDING.md`, `docs/TEST_PLAN.md`, `README.md`, `AGENTS.md`,
  `NOTICE.md`, `LICENSE`, `rust-toolchain.toml`, `design/README.md`.
- Frust project scaffolded at `app/` (crate `ytm_android`, org `dev.ytmrs`, app id
  `dev.ytmrs.ytm_android`, `frust-ui 0.6.9`, `frust-material 0.6.9`).
- Toolchain (user-local, no emulator or system image): Temurin JDK 21.0.13.1+2,
  Android cmdline-tools `17093898_latest`, platform-tools 37.0.3,
  `platforms;android-36`, `build-tools;36.0.0`, NDK `28.2.13676358`,
  `cargo-ndk 4.1.2`; `scripts/android-env.sh` sets the environment.
- `frust doctor` in `app/`: all Android checks pass; only optional web tooling
  warnings remain.
- Unmodified starter debug APK: BUILD SUCCESSFUL (22.1 MB; see `docs/BUILDING.md`).

### Phase 1: app shell (2026-12-20)
- `app/src/lib.rs`: root component with a Material 3 `scaffold`, top app bar and
  bottom `navigation_bar` over four destinations (`app/src/app.rs`: `Tab` + `AppState`).
- Screens in `app/src/screens/`:
  - **Home** — welcome text, "Open search" action that selects the Search tab,
    explicit "no home data loaded" card.
  - **Search** — controlled `search_bar` with hint; empty-query prompt vs.
    query-echo card that states no catalog backend is connected and no network
    request is made. Query is retained in `AppState`.
  - **Library** — explicit empty library and "signed out, no credentials stored"
    states.
  - **Settings** — `Dark theme` switch that calls `crate::theme::apply` and About
    cards (app name, license/attribution).
- `app/src/theme.rs`: light/dark baseline scheme applied with `set_app_theme`
  (first Material 3 theme seam; seed colours wait for the approved design).
- Pure state tests added in `app/src/app.rs` (tab index round-trip, out-of-range
  fallback, default state); compiled for Android via clippy, **not executed**
  (no host build: `fontconfig` pkg-config is absent).
- Verification: `cargo fmt --check` pass; `cargo clippy --locked --target
  aarch64-linux-android --all-targets -- -D warnings` pass (0 warnings);
  debug APK builds successfully: `app/build/android/app/outputs/apk/debug/app-debug.apk`
  (40,947,113 bytes; package/minSdk/targetSdk unchanged; see `docs/BUILDING.md`).

### Phase 1: workspace and portable core (2026-12-20)
- Root Cargo workspace (`Cargo.toml`, shared `Cargo.lock`, members `app` and
  `crates/ytm-core`); profiles moved from `app/Cargo.toml`; Frust pins tightened
  to `=0.6.9` (D-007, D-008).
- `crates/ytm-core`: `CoreError`, locale, models (UI-free `UvRect`), injectable
  `HttpTransport`/`ReqwestTransport` over rustls ring + webpki roots (D-009),
  `StateStore` (`MemoryStore`, `FileStore`), anonymous `Api` (web metadata cache,
  retries/backoff, status classification, safe error messages), and anonymous
  search (`search_songs_page`, `search_more`, `search_lead`, fixtures).
- Fixture tests: 28 unit + 8 integration tests pass on host; no test touches a
  live YouTube endpoint.
- Verified: `cargo fmt --all -- --check`; `cargo test --locked -p ytm-core`;
  `cargo clippy --locked --all-targets -- -D warnings`;
  `cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings`;
  debug APK rebuild from `app/` with the workspace lockfile (40,947,105 bytes).

## Not done / limitations

- **No device or emulator**: nothing has been installed, launched, tapped, or
  visually verified. Build success and clippy are compile-time evidence only.
- Frust maturity gate and Rust-to-UI runtime proof (Phase 0 exit criterion 4)
  remain pending on a device.
- No M3E Canvas design yet (Phase 2); shell uses baseline Material 3 colours only.
- `crates/ytm-core` extracted (models, locale, typed errors, anonymous InnerTube
  transport, fixture-backed search, cache store); not yet wired into the UI.
  No catalog data, sign-in, playback, Media3/MediaSession yet.
- `cargo test` not runnable on this host yet (`fontconfig` dev files missing).
- Upstream ytm-rs tests not run (missing desktop system libraries).
- `android.permission.INTERNET` appears only via the merged Frust embedding
  manifest; declare it explicitly in the app manifest when networking starts.
- Debug APK size grew from 22 MB to 41 MB after shell code (native lib 17.7 MB);
  unexplained ~17 MB padding gap in the zip before the manifest — inspect before
  release sizing claims.

## Commands run (2026-12-20, earlier shell milestone)

| Command | Result |
|---|---|
| `cargo fmt --check` (in `app/`) | pass |
| `cargo clippy --locked --target aarch64-linux-android --all-targets -- -D warnings` | pass |
| `cargo check --locked --target aarch64-linux-android` | pass |
| `frust build apk --debug --target-platform android-arm64` | pass — 40.9 MB APK |
| `aapt2 dump badging app-debug.apk` | package/minSdk/targetSdk verified |

## Next concrete action

1. Set up a workspace so shared crates live at `crates/ytm-core` and can be
   tested from the workspace (`cargo test -p ytm-core`).
2. Extract the anonymous search slice from upstream ytm-rs (`model.rs` minus
   egui helpers, `ytmapi.rs` with injectable session store, search parsing) with
   fixture-based tests and typed errors.
3. Wire search into the Search screen off the UI thread (generation epoch,
   debounce, explicit Idle/Loading/Empty/Error/Ready states).
4. On a physical device: run the Frust maturity gate, verify navigation/theme/
   search data flow on-device, then start the Media3 playback proof of concept.
