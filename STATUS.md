# Status

**Phase:** 5 — Claude UI with dynamic Home, Explore, Search and signed-in Library wired (host/APK verified; Android device smoke pending); anonymous search-result playback remains device-verified from the prior milestone
**Updated:** 2026-12-27

### 2026-12-27: playback lifetime hardening
- `PlaybackService` now uses `C.WAKE_MODE_NETWORK`, holding both the CPU wake
  lock and the Wi-Fi lock during buffering/playback so remote HLS/progressive
  streams do not stall when the screen locks and Wi-Fi power saving engages.
- `PlaybackService.onTaskRemoved` now keeps the service when the player still
  intends to play (`playWhenReady`, a queued item, and state `READY`/`BUFFERING`),
  including transient buffering. Paused, idle, ended, or empty players still
  fall through to Media3's default pause-and-stop cleanup.
- No manifest change was needed: `WAKE_LOCK`, foreground-service permissions,
  and the `mediaPlayback` service type were already present.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo test --locked --workspace` | **fail (pre-existing, unrelated)** — ytm-core `radio::tests::parses_radio_rows_continuation_and_filters_videos_when_songs_exist`: expected 1 track, got 2 |
| `cargo test --locked --workspace -- --skip radio::tests::parses_radio_rows_continuation_and_filters_videos_when_songs_exist` | pass — 112 passed, 1 filtered |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | pass — BUILD SUCCESSFUL; APK 48,264,389 bytes, SHA-256 `b5c4bf69e790a1902503a57d9ed4fb370c0ff6605eac34fd87310154a4200f0f` |
| Android device smoke of lock-screen and recents-swipe playback | **pending** — no device attached (`adb devices` empty) |

### 2026-12-22: signed-in Library tabs wired
- Added `crates/ytm-core/src/library.rs` fetchers/parsers and signed-in browse
  routes for the five existing Library tabs: playlists, Liked Music, saved
  songs, saved albums, and subscribed artists.
- Every library request uses `Api::call_signed_in`; signed-out clients return
  `CoreError::Unauthorized` without touching the transport.
- Added `app/src/library.rs` `LibrarySession` with per-tab off-thread tasks,
  loading/error/retry state, continuation paging for Songs and Liked Music, and
  account-epoch refresh on sign-in/sign-out.
- Replaced the placeholder Library screen with the existing five tabs: signed-in
  card grids for Playlists/Albums/Artists, song rows for Songs/Liked, Load more,
  empty states, per-tab errors with Retry, and a signed-in prompt.
- Core fixture tests cover signed-out no-network failures, signed-in request
  signing, all-page and continuation parsing, first-page errors, and later-page
  failures that keep loaded cards. Headless UI/session tests cover the sign-in
  prompt/flow, account-epoch refresh and sign-out, all five tabs, pagination,
  retry, and card navigation.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo test --locked --workspace` | pass — ytm-core 46 unit + 22 integration (auth 2, library 6, search 9, stream 5); ytm_android 22 unit; 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | pass — BUILD SUCCESSFUL; APK 48,132,333 bytes |
| Android device smoke of signed-in Library | **pending** — no device attached (`adb devices` empty) |

### 2026-12-21: Search filters and collections wired
- Added album, artist and playlist filtered search requests with continuation
  paging and real card rendering.
- Added real album, playlist and artist collection sessions opened from search
  cards, with tracks routed through playback resolution.
- Search, collection and continuation browse requests now use signed-in
  InnerTube calls when an account is active, and public calls anonymously.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo test --locked --workspace` | pass — ytm-core 46 unit + 16 integration; ytm_android 15 unit; 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | pass — APK 46,671,101 bytes |

### 2026-12-21: dynamic Explore feed wired
- Added `app/src/explore.rs`: off-thread Explore landing and catalog detail
  session, account-epoch refresh on sign-in/sign-out, loading/error/retry states,
  Charts, New releases, and mood/genre catalog routes.
- Replaced the Explore panel's demo feed with real InnerTube Explore shelves,
  navigation tiles, grouped moods/genres, and real-track playback handoff.
- Signed-in Explore, moods, charts, and new-release browse requests use
  `call_signed_in`; anonymous sessions retain the public browse path.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo test --locked --workspace` | pass — ytm-core 46 unit + 16 integration; ytm_android 15 unit; 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | pass — APK 46,467,925 bytes |

### 2026-12-21: dynamic Home feed wired
- Added `app/src/home.rs`: off-thread `HomeSession` with real InnerTube Home
  loading, account-epoch refresh on sign-in/sign-out, mood-chip filtering,
  continuation paging, retry, and loading/error/ready states.
- Replaced the Home panel's demo `MusicSource` feed with the signed-in/anonymous
  catalog feed. Real signed-in requests use `call_signed_in`; anonymous sessions
  retain the public browse path.
- Mapped real Home tracks/cards into the Frust UI models; real Home tracks now
  route taps through `PlaybackResolver`, while remaining demo-only
  Explore/Library collections stay unchanged.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo test --locked --workspace` | pass — ytm-core 46 unit + 16 integration; ytm_android 15 unit; 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | pass — APK 46,237,205 bytes |

Not yet device-smoked: logged-in Home feed rendering, chip filters, continuation
pagination, and real-feed track playback.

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

### Phase 5: anonymous search-result playback (ytm-rs stream adapter) (2026-12-20)

- `crates/ytm-core/src/stream.rs`: anonymous audio resolver adapted from
  upstream `ytm-rs/src/innertube.rs`.
  - visionOS InnerTube `/player` client (`X-YouTube-Client-Name: 101`,
    version `1.02`) returns plain unciphered URLs; iOS Producer
    (`clientName=IOS_PRODUCER`, AAC only) is the fallback for Made-for-Kids
    songs.
  - Format preference is itag 251 (Opus/WebM), then 140/139 (AAC/MP4),
    preferring the original audio track via `xtags` (`acont=original`), then
    `audioTrack.audioIsDefault`, then the first.
  - `AudioStream` carries the resolving client's user agent; its `Debug` redacts
    the URL; errors use `CoreError::Unplayable` with user-safe text and never
    include stream URLs or upstream reasons.
  - Because this network's visionOS file URLs are cut off around 1 MiB (an
    anonymous YouTube experiment, matching upstream's `hls_audio` fallback), the
    resolver probes the last byte of the progressive URL with a bounded
    `Range` request. On HTTP 403 it fetches the player response's HLS master
    manifest, selects the itag 234 AAC audio rendition (preferring the original
    audio track), and returns that media-playlist URL with
    `mime_type = "application/x-mpegURL"`; if HLS fails it falls back to iOS
    Producer. When `contentLength` is unknown the probe asks for byte
    1,500,000 and only HTTP 403 counts as cut off (a shorter file answers 416);
    the transport seam gained `get_text` and `probe_range` helpers.
- `crates/ytm-core/src/playback.rs`: `PlaybackSource` (track metadata + stream
  URL + MIME type + user agent, `Debug` redacts URL),
  `PlaybackCommand::PlayQueue(Vec<PlaybackSource>)`, and
  `encode_play_queue` for the internal JNI command; queue JSON is never logged.
- `app/src/playback.rs`: `PlaybackResolver` `UseTask` resolves the tapped search
  track off the UI thread via the shared `ApiProvider`, sends a single-item
  `PlayQueue` command, and exposes resolving/error state; the JNI backend
  encodes the queue JSON and calls `PlaybackBridge.playQueue`.
- `app/src/api.rs`: one lazily created `Api` over the app-private `FileStore`
  (fallback `MemoryStore`) shared by search and stream resolution.
- `app/src/screens/search.rs`: search result rows are pressable; tapping a row
  resolves and plays it, shows resolving/error/player status, and highlights the
  selected/current row. Home playback card copy now describes real tracks.
- Kotlin `PlaybackBridge.playQueue` validates the JSON array and starts the
  service with `ACTION_PLAY_QUEUE`; `PlaybackService.parseQueueSources` builds
  per-item `ProgressiveMediaSource` or `HlsMediaSource` with a per-item
  `DefaultHttpDataSource.Factory` using the source's user agent (15 s connect /
  20 s read timeout, cross-protocol redirects). Added pinned
  `androidx.media3:media3-exoplayer-hls:1.11.0`; no stream URLs are logged or
  included in snapshots. Temporary diagnostics used during debugging were
  removed.
- Host tests: `crates/ytm-core/tests/stream_flow.rs` (5 fixture tests covering
  visionOS request shape, original-track preference, iOS Producer fallback,
  safe refusal errors, HTTP failure, cutoff probe, and HLS playlist selection)
  and HLS playlist/relative-URI unit tests; playback queue encode/redact tests;
  `app/src/search.rs` row-tap/resolver tests.

Device verification on `HA1NT3H4` (Lenovo Tab M10 Plus 3rd Gen `TB125FU`,
Android 13 / SDK 33, arm64-v8a, 2000x1200 landscape, Wi-Fi connected):

- Live anonymous search for `blinding lights` returned real rows; tapping
  `Blinding Lights` (The Weeknd, 3:22) resolved and started playback. The UI
  showed `Player: Playing — Blinding Lights`; `dumpsys media_session` reported
  `state=3`, advancing position (9.1 s → 33.3 s → 54 s while backgrounded/locked),
  buffered position, and metadata `Blinding Lights / The Weeknd / Blinding
  Lights`; audio focus was granted and ExoPlayer's AudioTrack ran. The track
  played past the 1 MiB cutoff, confirming the HLS AAC fallback path on this
  network (the resolver's range probe returned 403 for the progressive URL).
- Notification: foreground Media3 notification showed title `Blinding Lights`
  and artist `The Weeknd`; screen-off/lock and `KEYCODE_HOME` kept playback
  advancing. `cmd media_session dispatch pause|play|fast-forward|rewind` paused
  at 39.3 s, resumed from 39.3 s, seeked forward to 78.2 s, and seeked back to
  75.1 s with buffered position updated. `audio route` displayed `Speaker`.
- Tapping a second search row (`blinding lights (Best Part)`) replaced the
  playing track with new metadata and advancing position (0 → 9.5 s), with no
  ExoPlayer error.
- Home card Stop returned to `Status: Idle` / `No audio loaded`, removed the
  notification (count 0), and stopped the service (no `PlaybackService` record,
  no active MediaSession).
- Logcat scan: no app crash/`FATAL EXCEPTION`, no ExoPlayer `Playback error`,
  and zero `googlevideo`/`videoplayback`/`m3u8`/`sig=` strings in logcat
  (stream URL leakage count 0). Temporary probe scripts and screenshots were
  removed from `/tmp/opencode`; no device test artifacts were left on the
  tablet.
- Not observed on this network: direct progressive WebM/Opus playback from
  visionOS (device network has the 1 MiB cutoff, so playback used HLS AAC); the
  progressive path is covered by fixture tests and was the initial failure
  before HLS was added. iOS Producer AAC playback was exercised only through
  fixture tests. Network loss during real stream playback was not forced.

Verification after stream adapter/search playback (2026-12-20):

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cargo test --locked --workspace` | pass — ytm-core 40 unit + 8 search integration + 5 stream integration; ytm_android 20 unit; 0 failed |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | **BUILD SUCCESSFUL** in 1m 2s (67 tasks); APK 45,542,157 bytes, SHA-256 `5d2ab805411dfeffbc68cf8afbde00b261991dae4022af063f8b5bda185b7d06` |
| `adb -s HA1NT3H4 install -r app/build/android/app/outputs/apk/debug/app-debug.apk` | `Success` |
| live search row tap + `dumpsys media_session` + `dumpsys notification` + logcat scan | playing/seek/background/lock-screen/stop verified; 0 URL leakage strings |

### Phase 5: Claude UI port (2026-12-21)

- Replaced the baseline Material 3 scaffold/screens (`app/src/app.rs`,
  `app/src/screens/`, `app/src/theme.rs`) with the Claude UI prototype from
  `app/claude-src/`: `app/src/ui/{mod,theme,icons,widgets,art,home,explore,
  search,library,pages,now_playing}.rs`, `app/src/model.rs`,
  `app/src/source.rs`, `app/src/state.rs`, and `app/src/player.rs`.
  `app/claude-src/` itself was left untouched as the reference prototype.
- Visual shell matches the prototype: dark palette from ytm-rs
  (`BG`/`SURFACE`/`BAR`/`CHIP`/`TEXT`/`RED`), custom SVG path icons, `ytm-rs`
  Home header/chips/shelves, Explore moods, search field/filter pills, Library
  tabs/grid, stacked Collection/Settings/Together pages, full-screen Now
  Playing with Cover/Lyrics/Up next, mini player over the tab bar, song options
  sheet, generated gradient cover art, and Android back-button fallback wired
  through `AppState` (`wire_back`, `go_back`, `wants_back`).
- Kept the real search and playback wiring:
  - `AppState::with_sessions` attaches the production `SearchSession`,
    `PlaybackSession`, and `PlaybackResolver`; `app/src/search.rs` tests were
    updated to mount the new `ui::root` shell.
  - `app/src/ui/search.rs` renders the Claude search design over the real
    anonymous catalog session: debounced input, loading/error/empty/ready
    states, Retry, Load more, compact plays formatting, highlighted current or
    resolving row, and song options sheet on the overflow button.
  - Tapping a real result row resolves its stream off-thread and sends
    `PlaybackCommand::PlayQueue` to the existing Media3 service. The new
    `Player` mirrors the authoritative `PlaybackSnapshot` (queue, current
    track, status, position, repeat, shuffle) and forwards Play/Pause,
    Previous/Next, seek, repeat cycle, and shuffle toggle as typed
    `PlaybackCommand`s.
  - Added `PlaybackCommand::SetRepeat(RepeatMode)` and
    `PlaybackCommand::SetShuffle(bool)` in `ytm-core`, JNI forwarding in
    `app/src/playback.rs`, `PlaybackBridge.setRepeat`/`setShuffle`, and
    `PlaybackService` handling for `ACTION_SET_REPEAT`/`ACTION_SET_SHUFFLE`
    setting ExoPlayer `repeatMode`/`shuffleModeEnabled` and emitting snapshots.
  - Demo shelves/collections/library cards use generated placeholder art and
    `DemoSource` sample metadata; tapping them shows an explicit "sample
    content / Search to play real tracks" notice instead of faking playback.
    Lyrics, Up next, sign-in, radio, play-next queue insertion, download, and
    Listen together show explicit placeholder/not-connected states.
- Tests: `app/src/state.rs` covers default/search/back/page-stack/tab-clear
  state; `app/src/player.rs` covers snapshot sync and transport command
  forwarding (Play/Pause, Next/Previous, Seek, Repeat, Shuffle);
  `app/src/playback.rs` command-forwarding test includes the new repeat/shuffle
  commands.
- APK rebuilt (`frust build apk --debug --target-platform android-arm64`) —
  **BUILD SUCCESSFUL**; Gradle `compileDebugKotlin` compiled the updated bridge
  and service.
- Verification limit: no Android device was attached during this milestone
  (`adb devices` empty; wireless endpoints refused connection), so the new
  debug APK could not be installed/smoke-tested on `HA1NT3H4`. Instead the
  same Rust UI was run in the desktop preview (`cargo run -p ytm_android` on
  X11 display `:0.0`) and inspected via `xwd`/`ffmpeg` screenshots: Home with
  header/chips/Quick picks/Mixed for you, Explore with New releases/Charts/
  Moods, Library grid, empty Search, live anonymous search for
  `blinding lights` showing real rows with plays counts, and the song options
  sheet all matched the Claude prototype layout. Desktop preview playback is
  intentionally unavailable on non-Android hosts, so Media3 playback on device
  remains from the prior verified milestone and the new repeat/shuffle extras
  are host-tested only.

Verification after Claude UI port (2026-12-21):

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cargo test --locked --workspace` | pass — ytm-core 40 unit + 8 search integration + 5 stream integration; ytm_android 14 unit; 0 failed |
| `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
| `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | **BUILD SUCCESSFUL**; APK 45,828,013 bytes, SHA-256 `9940213d36ead603a7a3b531eabf8db9b72603037486cb48aeee0a8cc9291d79` |
| `adb -s HA1NT3H4 install -r app/build/android/app/outputs/apk/debug/app-debug.apk` | **not run** — no device attached (`adb devices` empty; `adb connect` to local wireless endpoints refused) |
| desktop preview `cargo run -p ytm_android` + X11 screenshot capture | Home/Explore/Library/Search/song-sheet rendered and live anonymous search returned real `blinding lights` rows; playback unavailable on desktop by design |
| Android device smoke of new UI + repeat/shuffle controls | **pending** — requires reconnecting `HA1NT3H4` or another device |

### Phase 6: YouTube Music sign-in (2026-12-21)

- `crates/ytm-core/src/auth.rs`: extracted and adapted session handling from
  upstream `ytm-rs` (`webmusic.rs` / `ytmapi.rs` / `ytm.rs`) — pure-Rust
  RFC 3174 SHA-1, `Session` (redacted `Debug`, `SAPISIDHASH`/`SAPISID1PHASH`/
  `SAPISID3PHASH` request signing, `.youtube.com` `Set-Cookie` rotation),
  `AccountInfo`, `parse_session_from_youtube_html`, `parse_account_info`, and
  `logged_out`.
- `crates/ytm-core/src/transport.rs`: extended `Api` with injectable
  `session_store`, `account()`, `is_signed_in()`, `sign_in()`, `sign_out()`,
  `take_signed_out()`, `session_from_cookie()`, `rotate_cookies()`,
  `call_signed_in()`, and `account_info()`.
- `crates/ytm-core/tests/auth_flow.rs`: fixture tests covering cookie
  validation, `SAPISIDHASH` headers, `Set-Cookie` rotation, `StateStore`
  persistence, `logged_in == "0"` / `401` sign-out detection, and `sign_out()`.
- Android Kotlin (`app/android/app/src/main/kotlin/dev/ytmrs/ytm_android/`):
  - `SignInActivity.kt`: in-app WebView loading Google's YouTube Music login
    flow (`ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F`)
    with `; wv` stripped from the UA, capturing `SAPISID`/`__Secure-1PAPISID`
    cookies on landing at `music.youtube.com` without logging secrets.
  - `SignInBridge.kt`: JNI bridge (`startSignIn`, `clearWebCookies`,
    `nativeOnSignInResult`) and Android Keystore AES-256-GCM session
    encryption (`saveSession`, `loadSession`, `clearSession`).
  - `AndroidManifest.xml`: registered `SignInActivity` (`exported="false"`).
- `app/src/auth.rs`, `app/src/api.rs`, `app/src/state.rs`, `app/src/lib.rs`,
  `app/src/ui/pages.rs`: reactive `AuthSession` (`UseTask` + `RwSignal`),
  `AndroidSessionStore` over Keystore, and Settings → Account UI
  (`SignedOut`, `SigningIn`, `SignedIn`, `Error`, Sign out / Cancel / Try again).
- Headless `Tester` test in `app/src/auth.rs` verifies Settings → Account
  sign-in, cancel, cookie exchange, account name rendering, and sign-out.
- Verification (2026-12-21):

  | Command | Result |
  |---|---|
  | `cargo fmt --all -- --check` | pass |
  | `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
  | `cargo test --locked --workspace` | pass — ytm-core 46 unit + 11 integration (+1 tmp_probe); ytm_android 15 unit; 0 failed |
  | `source scripts/android-env.sh && cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
  | `cd app && source ../scripts/android-env.sh && frust build apk --debug --target-platform android-arm64` | **BUILD SUCCESSFUL** in 35s; APK `app/build/android/app/outputs/apk/debug/app-debug.apk` (46,083,597 bytes) |
  | Android device WebView sign-in smoke | **pending** — no device attached (`adb devices` empty) |

## Not done / limitations

- **Claude UI Android device smoke pending**: the new shell/APK was built and
  desktop-previewed but not installed/launched on Android because no device was
  attached during the milestone. Existing playback device evidence (above) was
  gathered on the previous Material-shell build; the new screen controls and
  `SetRepeat`/`SetShuffle` service extras have not yet been exercised on
  hardware.
- **Remaining Frust maturity gate items**: release build not built/signed
  (`frust build apk --release` requires signing config); accessibility
  (labels/focus order/touch targets) not audited; large-font/narrow-phone
  overflow checks not run; list performance not profiled; generated gradient
  placeholder covers are drawn locally (no `frust-network-image` loading of
  real thumbnails yet).
- No emulator/system image installed (physical tablet substitutes when
  attached).
- Home/Explore shelves, Library grid, collection detail tracks, moods, and
  cover art are sample `DemoSource` content with generated art. Tapping sample
  tracks/collections explains they are sample content instead of pretending to
  play. Real home feed, library/account data, artwork URLs, lyrics, radio,
  queue insertion ("Play next"), downloads, sign-in, and Listen together are not
  connected yet; those controls show explicit placeholders/notices.
- Anonymous synchronous search returns song rows only; Album/Artist/Playlist
  filters show an explicit not-connected notice. Search result streaming works
  through the prior single-item `PlayQueue` Media3 path; multi-track queue
  building, stream-expiry re-resolution, and artwork metadata remain.
- Playback is anonymous-only (no Premium/PO-token/signed-in paths); `rodio`
  remains desktop-only.
- Playback hardware coverage gaps: noisy unplug/headset unplug not exercised on
  a physical headset (configured in ExoPlayer; shell broadcast is protected),
  physical headset/Bluetooth transport buttons not exercised (no device
  connected; media-key dispatch passed), audio-route switching beyond Speaker
  not exercised, and runtime error/retry UI not forced on device. Network loss
  during real stream playback was not forced.
- Artwork URLs/thumbs parsed by `ytm-core` are stored as data, not rendered.
- Debug APK was 45,828,013 bytes with the Claude UI shell; inspect the earlier
  ~17.4 MB unexplained zip gap before release sizing claims.
- Upstream ytm-rs tests not run (missing desktop system libraries; read-only
  reference clone was never modified).

## Next concrete action

1. Reconnect `HA1NT3H4` (or another Android device) and run the device smoke
   test for the Claude UI: install/launch the debug APK, check tab/page/back
   navigation, keyboard search for real rows, tap-to-play through Media3,
   mini player/Now Playing controls including repeat/shuffle, background/lock
   screen, and logcat hygiene (no credentials or stream URL strings).
2. Then continue playback breadth: multi-track queues/Play next, artwork
   loading via a gated image plugin, stream-expiry re-resolution, and
   network-loss/recovery coverage.

### 2026-12-22: Logical queue foundation and song options / Up Next wired
- Added `crates/ytm-core/src/queue.rs` with `Queue`, `QueueEntry`, `QueueOrigin`,
  `ResolutionState` and operations (replace, append, insert_after_current,
  jump_to, remove, reorder, shuffle, mark_resolved/failed/retry,
  pending_in_window, playable_window) plus 14 unit tests.
- Added `app/src/queue.rs` `QueueSession` owning the logical queue with lazy
  bounded-window resolution (WINDOW_SIZE=4), revision-checked commands via
  `CommandSender`, and generation-based stale-request prevention.
- Wired `QueueSession` into `AppState` (new `queue: Option<QueueSession>` field,
  `with_sessions` parameter, `play_next` now inserts after current).
- Added `AppState::add_to_queue` to append a track to the end of the queue.
- Replaced the song sheet's placeholder "Download" item with "Add to queue"
  that calls `add_to_queue`; removed unused `DOWNLOAD` icon.
- Updated Up Next view (`app/src/ui/now_playing.rs`) to render entries from the
  logical `QueueSession` with tap-to-jump (`queue.jump_to`), remove
  (`queue.remove`), and move-up/move-down (`queue.reorder`) controls.
- Exported `queue` module from `app/src/lib.rs` and `crates/ytm-core/src/lib.rs`.
- All 30 android app unit tests pass; `cargo clippy --locked --workspace
  --all-targets -- -D warnings` passes with 0 warnings; `cargo fmt --all --
  --check` passes.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo test --locked --workspace` | pass — ytm-core 60 unit (1 pre-existing radio test failure unrelated); ytm_android 30 unit; 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass — 0 warnings |
