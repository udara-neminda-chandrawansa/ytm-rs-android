# Status

**Phase:** 1 — anonymous catalog search wired into the Frust Android UI and headlessly host-tested; debug APK builds (no device test possible)
**Updated:** 2026-12-20

## Completed

### Phase 0: reconnaissance, toolchain, and first build (2026-12-18 → 2026-12-20)
- Git repository on `main`; read-only upstream clones in gitignored `upstream/`
  (`ytm-rs` @ `c6be612`, GPL-3.0-only, 140k LOC; `frust` @ `f5cb205`, 0.6.9).
- `docs/UPSTREAM_AUDIT.md`, `docs/ANDROID_ARCHITECTURE.md`, `docs/DECISIONS.md`
  (D-001…D-009), `docs/BUILDING.md`, `docs/TEST_PLAN.md`, `README.md`, `AGENTS.md`,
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
- Screens in `app/src/screens/`: Home, Search, Library, Settings; Home has a
  working "Open search" action, Settings has a working light/dark theme toggle.
  Search was data-free at this milestone; the search wiring below supersedes that.
- `app/src/theme.rs`: light/dark baseline scheme applied with `set_app_theme`
  (seed colours wait for the approved M3E design).
- Pure state tests in `app/src/app.rs` (tab index round-trip, out-of-range fallback,
  default state).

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

### Phase 1: anonymous search wired into the UI (2026-12-20)
- `app/src/search.rs` (`SearchSession`):
  - owns one Frust `UseTask<SearchPage>`, so network requests and the 300 ms
    debounce sleep run off the UI thread on Frust's tokio runtime;
  - `set_query` stores the trimmed query and restarts the task; `UseTask::restart`
    aborts the superseded request and its generation guard drops stale results;
  - `load_more` fetches the next continuation page and appends tracks;
  - `retry` re-runs the stored request after an error;
  - the core `Api` is built lazily on the first request over the app-private
    `FileStore` at `frust::paths::data_dir()/ytm-android/web-state.json`
    (falling back to `MemoryStore` when unavailable);
  - `ApiFactory` is injectable so tests use fixture transports and never touch live
    endpoints. UI displays only user-safe `CoreError` strings.
- `app/src/screens/search.rs`:
  - controlled Material 3 outlined `text_field` with search icon, hint/supporting
    text, and IME input wired to `AppState::search_query` + `SearchSession`;
  - explicit prompt, loading, empty, error and ready cards, plus Retry and Load
    more buttons;
  - result rows show title, artists, album, formatted duration, compact plays
    (`2.8K plays`), and Explicit/Video markers.
- Home screen copy now points to the working anonymous catalog search.
- `app/android/app/src/main/AndroidManifest.xml` declares
  `android.permission.INTERNET` explicitly for catalog requests.
- `app/Cargo.toml` adds `ytm-core` path dependency and dev-dependencies
  `frust-ui/test-support` + `serde_json` for headless `frust::testing::Tester`
  tests.
- Headless fixture tests in `app/src/search.rs` cover debounce/superseding,
  fixture parsing into rows, continuation paging, transport error → Retry, IME
  text entry through the controlled field, result rendering and Load more.
  No test makes a live network call.

### Verification — latest milestone (2026-12-20)

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` (repo root) | pass |
| `cargo test --locked --workspace` (repo root) | pass — ytm-core 28 unit + 8 integration; ytm_android 11 unit (including 3 headless `Tester` search tests); 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | **BUILD SUCCESSFUL in 11s**; APK 45,150,649 bytes |
| `aapt2 dump badging` / `dump permissions` on the APK | package `dev.ytmrs.ytm_android`, minSdk 29, targetSdk 36, `android.permission.INTERNET` present |

APK: `app/build/android/app/outputs/apk/debug/app-debug.apk` —
`e01b8c276a47c0b5a3562e7311970da17c8771b0bdaaea8297f3dc72fa776b92`
(45,150,649 bytes; native lib 21,918,992 bytes). **Not installed or launched**:
no device or emulator attached. Build and headless host tests are the only
evidence; live Android network behavior and on-device UI are unverified.

## Not done / limitations

- **No device or emulator**: nothing has been installed, launched, tapped, or
  visually verified on Android. Frust maturity gate and Rust-to-UI runtime proof
  remain pending on a device; headless `Tester` tests are host evidence only.
- No live Android network request has been made or verified; TLS/reqwest and
  cache writes are compile-checked and fixture-tested on host only.
- No M3E Canvas design yet (Phase 2); shell uses baseline Material 3 colours only.
- Home feed, Library, signed-in account flows, artwork images, and playback are
  not implemented. No Media3/MediaSession code yet; `rodio` is not portable.
- Artwork URLs/thumbs parsed by `ytm-core` are stored as data, not rendered.
- Debug APK grew from 22 MB → 41 MB → 45 MB as shell/network code was added;
  ~17.4 MB of unexplained zip gap before `AndroidManifest.xml` remains,
  unchanged from earlier builds — inspect before release sizing claims.
- Upstream ytm-rs tests not run (missing desktop system libraries; read-only
  reference clone was never modified).

## Next concrete action

1. When a physical Android device is available: run the Frust maturity gate and
   verify navigation, theme, IME/text entry, live anonymous search, offline
   error/Retry, Load more and logcat on-device.
2. Then start the Media3/MediaSession playback proof of concept per D-004.
