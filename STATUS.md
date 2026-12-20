# Status

**Phase:** 5 — Media3/MediaSession playback proof of concept device-verified; anonymous catalog search and Frust shell verified; ytm-rs stream adapter, M3E design, and remaining maturity-gate items pending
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

### Phase 5: Media3/MediaSession playback proof of concept (2026-12-20)

- `crates/ytm-core/src/playback.rs`: platform-neutral `PlaybackItem`,
  `PlaybackStatus`, `RepeatMode`, `PlaybackError`, `PlaybackSnapshot` (JSON
  decode/encode) and `PlaybackCommand`; unit tests for round-trip, optional
  fields, malformed JSON, retryability and typed commands. Exported from
  `ytm_core`.
- `app/src/playback.rs`: `PlaybackBackend` seam, `PlaybackSession` reactive
  `RwSignal`, process-cached `LAST_SNAPSHOT`, `update_from_service`, Android JNI
  backend over `frust-plugin` + `jni = 0.22.5`, and the
  `Java_dev_ytmrs_ytm_1android_PlaybackBridge_nativeOnState` export; host
  fallback returns a typed unavailable error. Host tests cover command
  forwarding, backend error snapshots, service snapshot updates, and the
  headless `Tester` Home playback card.
- Kotlin `PlaybackService : MediaSessionService`: authoritative ExoPlayer owner
  configured with `USAGE_MEDIA`/`AUDIO_CONTENT_TYPE_MUSIC`,
  `handleAudioFocus=true`, `setHandleAudioBecomingNoisy(true)`, and
  `WAKE_MODE_LOCAL`; builds a MediaSession, calls `addSession`, handles explicit
  command intents (start test queue, play, pause, seek, next, previous, stop),
  reports throttled JSON snapshots (immediate on player events, 500 ms while
  playing), maps `PlaybackException` codes to user-safe retryable/non-retryable
  messages, and reports output devices via `AudioDeviceCallback`.
- Kotlin `PlaybackBridge`: static JNI methods posting intents to the service and
  `nativeOnState` callback; rejects non-start commands with `ERROR_NOT_RUNNING`
  when the service is not running.
- `app/android/app/src/main/AndroidManifest.xml`: `FOREGROUND_SERVICE`,
  `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, `WAKE_LOCK`, `POST_NOTIFICATIONS`; service
  `exported=false`, `foregroundServiceType="mediaPlayback"` with Media3
  `MediaSessionService` intent filter. `MainActivity` requests
  `POST_NOTIFICATIONS` on SDK 33+.
- `app/android/app/build.gradle.kts`: pinned `media3-exoplayer:1.11.0` and
  `media3-session:1.11.0`.
- `scripts/gen-playback-test-tones.py` and
  `app/android/app/src/main/assets/test_tone_{a,b}.wav`: two original 12 s
  synthesized 22.05 kHz mono tones (provenance in `NOTICE.md`).
- `app/src/screens/home.rs`: playback POC card showing status, current
  title/metadata, progress, position/duration, buffered time, queue
  index/repeat/shuffle, audio output, error with retryability, and controls
  Play test audio, Play/Pause, Previous, Next, Back 5 s, Forward 5 s, Stop.

Device verification on `HA1NT3H4` (Lenovo Tab M10 Plus 3rd Gen `TB125FU`,
Android 13 / SDK 33, arm64-v8a, 2000x1200 landscape, Wi-Fi connected):

- **UI + service**: Home card started Tone A then auto-advanced to Tone B;
  status/metadata/position/buffered/queue/route (`Audio output: Speaker`)
  updated reactively. Pause, Play, Next, Previous, Forward 5 s, Back 5 s and
  Stop from the UI drove the service; `dumpsys media_session` confirmed
  playing/paused/ended states and metadata.
- **Foreground/background**: `dumpsys activity services` showed
  `isForeground=true foregroundId=1001` and a Media3 notification
  (`category=transport`, actions present); after `KEYCODE_HOME` playback kept
  advancing (position extrapolated from 2849 ms to 5854 ms over 3 s) and the
  foreground notification stayed active. Resuming the activity showed the live
  state.
- **Screen lock + lock-screen controls**: after `KEYCODE_SLEEP`/`KEYCODE_WAKEUP`
  the lock-screen media card showed `POC Tone A` / `ytm-rs-android synthesized
  test tone` and Previous/Next/Pause-Play controls; playback advanced while
  locked (0 → 5804 ms) and played through the queue; tapping lock-screen
  Pause/Play/Next changed session state.
- **Media keys**: `adb shell cmd media_session dispatch pause|play|next|previous`
  controlled the same session (state/metadata changed accordingly).
- **Audio focus loss**: with our ExoPlayer playing Tone B, opening
  `ytm_focus_test.wav` in Google Files' audio preview granted it audio focus
  (`dumpsys audio` focus stack); our session paused mid-track (`state=2`,
  position 6794 ms) and the UI showed `Status: Paused`, `POC Tone B`,
  `0:06 / 0:12`. After returning, Play resumed from 6794 ms (`state=3`).
- **Lifecycle/navigation/rotation**: switched Home → Search, rotated to
  portrait 1200x2000 and back to free landscape while playing; playback
  continued and the Home card showed the current live snapshot. Background/
  resume (`KEYCODE_HOME` then `am start -W`) retained playback and state.
- **Clean stop**: UI Stop released the MediaSession/ExoPlayer, removed the
  foreground notification (`notification count 0`), stopped the service
  (no `PlaybackService` record), and the UI returned to `Status: Idle` /
  `No audio loaded` with inactive controls disabled.
- **Log hygiene**: no `YtmPlaybackBridge`/snapshot errors, `FATAL EXCEPTION`,
  panic, or credential/stream URL log strings; the temporary
  `/sdcard/Download/ytm_focus_test.wav` used for the focus test was removed.
- **Not exercised on hardware**: wired-headset unplug/noisy handling
  (`setHandleAudioBecomingNoisy(true)` configured; no headset attached and
  Android denied shell `am broadcast -a android.media.AUDIO_BECOMING_NOISY`);
  physical headset/Bluetooth transport buttons (no device connected; media-key
  dispatch passed); audio-route switching beyond built-in Speaker; runtime
  error/retry UI path (covered by host tests/mapping, not forced on device).

Verification after POC (2026-12-20):

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cargo test --locked --workspace` | pass — ytm-core 34 unit + 8 integration; ytm_android 18 unit (including playback model/session/card tests); 0 failed |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | **BUILD SUCCESSFUL** in 36s (67 tasks); APK 45,352,373 bytes, SHA-256 `33846c77daaa244e698e0b4e784dfd99934ce41f3ac26f2ceda808f2d9d4bacd` |
| `adb -s HA1NT3H4 install -r app/build/android/app/outputs/apk/debug/app-debug.apk` | `Success` |
| final APK smoke (`am start -W`, Home → Play test audio → Stop) | played `POC Tone A` (`state=3`); after Stop: 0 sessions, 0 service records |

APK contents: `lib/arm64-v8a/libytm_android.so` 22,111,224 bytes,
`classes.dex` 10,906,836 bytes, `AndroidManifest.xml` 7,876 bytes,
`assets/test_tone_{a,b}.wav` 529,244 bytes each.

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
- Home feed, Library, signed-in account flows, and artwork images are not
  implemented. Playback exists only as the bundled-tone Media3/MediaSession
  proof of concept; the ytm-rs stream adapter, format matrix, artwork metadata,
  and network playback are not connected yet. `rodio` remains desktop-only.
- Playback POC hardware coverage gaps: noisy unplug/headset unplug not
  exercised on a physical headset (configured in ExoPlayer; shell broadcast is
  protected), physical headset/Bluetooth transport buttons not exercised (no
  device connected; media-key dispatch passed), audio-route switching beyond
  Speaker not exercised, and runtime error/retry UI not forced on device.
- Artwork URLs/thumbs parsed by `ytm-core` are stored as data, not rendered.
- Debug APK grew from 22 MB → 41 MB → 45 MB as shell/network/Media3 code was
  added; ~17.4 MB of unexplained zip gap before `AndroidManifest.xml` remains,
  unchanged from earlier builds — inspect before release sizing claims.
- Upstream ytm-rs tests not run (missing desktop system libraries; read-only
  reference clone was never modified).

## Next concrete action

1. Connect the ytm-rs stream adapter to the device-verified playback contract
   and service: resolve just-in-time stream URLs without logging them, verify
   the Media3 format matrix, keep queue/position authoritative in the service,
   and add network loss/recovery coverage.
2. Complete remaining maturity-gate items as they become applicable
   (accessibility audit, large-font check, release signing/build, nested-screen
   back, artwork image loading, list profiling).
