# Status

**Phase:** 1 — anonymous catalog search wired into the Frust Android UI, host-tested, and verified on a physical Android tablet; Frust maturity gate largely passed (remaining items noted below)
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

### Phase 1: physical-device gate and fixes (2026-12-20)

Device: Lenovo Tab M10 Plus 3rd Gen (`TB125FU`), serial `HA1NT3H4`,
Android 13 (SDK 33), arm64-v8a, 1200x2000 @ 240 dpi, system UI dark mode.
No emulator/system image is installed; the physical tablet is the device gate.

- **Theme initial-state fix**: `frust_material::install()` followed the
  platform dark setting until the first toggle, while `AppState::dark_mode`
  started `false`. Added `app::DEFAULT_DARK_MODE` and called
  `theme::apply(app::DEFAULT_DARK_MODE)` in `app!` setup so the first frame
  matches the shell state. Verified on the system-dark tablet: fresh launch
  renders light with `Dark theme` OFF; toggle ON renders coherent dark; toggle
  OFF returns coherent light.
- **Rotation relaunch fix**: with the generated manifest
  (`orientation|screenSize|keyboard|keyboardHidden|navigation|uiMode|fontScale`),
  rotating back from portrait to landscape produced
  `Config changes=20000480` (`CONFIG_SCREEN_LAYOUT` plus
  orientation/screenSize/window configuration) and Android relaunched the
  activity (`finishDrawing of relaunch`), resetting tab/search state. Added
  `android:launchMode="singleTop"` and
  `screenLayout|smallestScreenSize|density|layoutDirection` to
  `MainActivity`'s `configChanges` in
  `app/android/app/src/main/AndroidManifest.xml`. Rebuilt/reinstalled:
  portrait ↔ landscape now logs only `finishDrawing of orientation change`,
  keeps the same pid/activity, and retains query/results/theme.
- **On-device UI and lifecycle checks**:
  - Cold launch (`am start -W`, `LaunchState: COLD`, `TotalTime: 696 ms`);
    bottom navigation across Home/Search/Library/Settings; Home → Search
    action.
  - Search field focus opens the IME; typing updates the controlled field;
    back hides the IME without leaving the app; content resizes above the IME.
    Minor observation: resuming from background while the field remains
    focused re-shows the IME.
  - Tab switch (Home → Search) and background/resume (`KEYCODE_HOME`, then
    `am start -W`, `LaunchState: HOT`, same pid) retain query/results.
  - Back at the root moves the task to the background (launcher resumed);
    relaunching brings the task to the front (`HOT`) with state retained.
    No nested screens exist yet, so nested back is not applicable.
  - Portrait rotation and back to landscape retain the same pid/activity,
    query and results (screenshots verified).
  - Live anonymous search on Wi-Fi: `blinding lights` → 20 rows with
    title/artists/album/duration/plays; `daft punk` → 20 rows; `queen` → 20
    rows. Scrolled to the bottom and tapped `Load more`; a further row
    (`Somebody To Love`) appended without crash.
  - Offline error/retry: with Wi-Fi disabled (`Active default network: none`)
    searching `queen` showed `Search failed for "queen"` and
    `Network error: could not connect to YouTube Music`; after reconnecting
    Wi-Fi (network 103, ping OK) tapping `Retry` rendered `20 songs for
    "queen"`.
  - Logcat scan: no `FATAL EXCEPTION`, app panic, or crash; no
    cookie/authorization/token/googlevideo/visitorData strings in the app
    process log. Non-fatal platform `gralloc4`/`GraphicBufferAllocator`
    warnings appeared on one frame/resume.
- **Verification after fixes (2026-12-20)**:

  | Command | Result |
  |---|---|
  | `cargo fmt --all -- --check` | pass |
  | `cargo test --locked --workspace` | pass — ytm-core 28 unit + 8 integration; ytm_android 11 unit (including 3 headless `Tester` search tests); 0 failed |
  | `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
  | `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
  | `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | **BUILD SUCCESSFUL**; APK 45,150,649 bytes, SHA-256 `c9212b2630cddab4264b2899e3505b1fe2843353f5b0a89c00e896305ab7c5c1` |
  | `adb -s HA1NT3H4 install -r app/build/android/app/outputs/apk/debug/app-debug.apk` | `Success` |
  | `adb -s HA1NT3H4 shell am start -W -n dev.ytmrs.ytm_android/.MainActivity` | `Status: ok`, `LaunchState: COLD`, `TotalTime: 696` (after install) |

  APK: `app/build/android/app/outputs/apk/debug/app-debug.apk` —
  `c9212b2630cddab4264b2899e3505b1fe2843353f5b0a89c00e896305ab7c5c1`
  (45,150,649 bytes). The earlier theme-only build (before the manifest fix)
  was `2167b5d6c11fbf544871adae1155e523b57ee0fb3a8ae670994d826bd666e192`.

## Not done / limitations

- **Remaining Frust maturity gate items**: release build not built/signed
  (`frust build apk --release` requires signing config); accessibility
  (labels/focus order/touch targets) not audited; large-font/narrow-phone
  overflow checks not run; no artwork/images UI yet to exercise image loading;
  list performance not profiled beyond scrolling and `Load more`; nested-screen
  back behavior not applicable yet.
- No emulator/system image installed (physical tablet substitutes).
- Minor UX observation: resuming from background while the search field remains
  focused re-shows the IME (content resizes correctly).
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

1. Start the Media3/MediaSession playback proof of concept per D-004
   (foreground service, MediaSession, notification/lock-screen controls,
   background playback), using the now device-verified Frust shell.
2. Complete remaining maturity-gate items as they become applicable
   (accessibility audit, large-font check, release signing/build, nested-screen
   back).
