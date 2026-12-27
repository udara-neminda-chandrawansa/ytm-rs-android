# Android architecture (proposal)

Status: Phase 0 proposal, revised 2026-12-21 after the Frust Android shell,
anonymous-search flow, Media3/MediaSession playback proof of concept, and
anonymous search-result stream playback passed device checks. The UI shell was
ported to the Claude prototype design in `app/src/ui/` (desktop-previewed;
Android device smoke of the new shell pending). Resolved search results play
through the Media3 service (HLS AAC fallback on networks where the visionOS
progressive URLs are cut off around 1 MiB).

## Repository layout (as of 2026-12-21)

`frust create app --platforms android` produced the app package at `app/`
(crate `ytm_android`, Android application ID `dev.ytmrs.ytm_android`) with exact
pins `frust-ui =0.6.9` and `frust-material =0.6.9`, `.cargo/config.toml`
(`target-dir = "build/rust"`, Android link flags) and `android/` Gradle project.

The repository is now a Cargo workspace (D-008):

- root `Cargo.toml`: members `app` and `crates/ytm-core`, resolver 3, shared
  release/dev profiles moved from `app/Cargo.toml`;
- root `Cargo.lock`: one committed lockfile for the workspace (D-007);
- `app/`: Frust UI and Android shell only; `app/src/search.rs` owns the
  `SearchSession` (`UseTask<SearchPage>`) that debounces and cancels anonymous
  search requests off the UI thread, paginates continuations, and lazily opens
  the core over an app-private `FileStore`
  (`frust::paths::data_dir()/ytm-android/web-state.json`, falling back to
  `MemoryStore`); `app/src/home.rs`, `explore.rs`, and `collection.rs` own the
  other off-thread catalog sessions; `app/src/ui/` holds the Claude-designed
  shell (theme, path icons, widgets, network thumbnails with generated fallback
  art, Home/Explore/Search/Library screens, stacked pages, Now Playing and mini
  player); `app/src/state.rs` owns tabs, page stack, sheet/back handling and
  session slots; and `app/src/player.rs` mirrors the authoritative playback snapshot and sends
  typed transport commands. `app/src/playback.rs` owns the UI-facing
  `PlaybackSession`, process-cached snapshot, `PlaybackResolver` task, and the
  JNI command/callback bridge; `app/src/api.rs` shares one lazily opened core
  `Api` over the app-private store between search and stream resolution;
- `crates/ytm-core`: UI-free portable core extracted from upstream `ytm-rs`
  (models, locale, typed `CoreError`, injectable transport/store, anonymous
  search, anonymous audio stream resolution with HLS fallback in
  `src/stream.rs`, and the platform-neutral playback snapshot/command model in
  `src/playback.rs`). It has no `egui`, `rodio`, `wry`, `tao`, `keyring`,
  Media3, or desktop integration dependencies;
- `app/android/app/src/main/kotlin/dev/ytmrs/ytm_android/PlaybackService.kt`:
  authoritative Media3 `MediaSessionService` + ExoPlayer owner;
  `PlaybackBridge.kt`: static JNI command bridge and `nativeOnState` callback;
- `scripts/android-env.sh`: selects the pinned user-local Android toolchain.

Run Cargo/Gradle from `app/` for Frust APK commands (its `.cargo/config.toml` is
read relative to the working directory); run workspace checks from the root.

## Goals

- One Rust process for UI + application logic, rendered by Frust on Android.
- Portable core that does not depend on `egui`, `rodio`, `wry`, `tao`, or desktop
  filesystem assumptions.
- Android owns playback lifecycle: foreground service, MediaSession, notification,
  audio focus, lock-screen controls.
- Typed state and errors at every boundary; no "empty list means failure".

## Process and crate shape

```
┌──────────────────────────────────────────────┐
│ Android app process                          │
│                                              │
│  app/ (Frust)                                │
│    screens, navigation, theme, state         │
│            │  typed calls / events           │
│            ▼                                 │
│  crates/ytm-core                             │
│    api (InnerTube transport)                 │
│    catalog (search/browse parsing)           │
│    models                                    │
│    queue                                     │
│    lyrics                                    │
│    prefs/cache traits                        │
│            │  PlaybackCommand                │
│            ▼                                 │
│  android-audio adapter (Rust)                │
│            │  JNI                             │
│            ▼                                 │
│  Kotlin MediaSessionService + ExoPlayer      │
└──────────────────────────────────────────────┘
```

Rules:

- `ytm-core` has no UI, platform, or device dependencies.
- `app` never blocks rendering on network, disk, decoding, or playback.
- The Android media service is the single source of truth for playback state.
- Only the adapter translates between the Rust playback contract and Android.

Crates are created when the audit justifies them. The first one is `ytm-core`;
`ytm-api`/`ytm-models`/`ytm-lyrics` split out only if `ytm-core` becomes unwieldy.

## Core interface (conceptual)

```rust
// Initialization
pub fn init(config: CoreConfig) -> CoreHandle;

// Catalog
pub async fn search(&self, query: &str, filter: SearchFilter) -> Result<SearchPage, CoreError>;
pub async fn home(&self) -> Result<HomePage, CoreError>;
pub async fn album(&self, id: &str) -> Result<AlbumPage, CoreError>;
pub async fn artist(&self, id: &str) -> Result<ArtistPage, CoreError>;
pub async fn playlist(&self, id: &str) -> Result<PlaylistPage, CoreError>;

// Lyrics
pub async fn lyrics(&self, track: &TrackId) -> Result<LyricsSet, LyricsError>;

// Playback commands (adapter owns execution)
pub fn play(&self, item: QueueItem) -> Result<(), PlaybackError>;
pub fn pause(&self);
pub fn seek(&self, position: Duration);
pub fn next(&self);
pub fn previous(&self);

// Events
pub fn subscribe(&self) -> Receiver<CoreEvent>;
```

`CoreEvent` carries playback state, queue snapshots, lyric-line changes, auth-state
changes, and typed errors. Events are throttled for progress updates; state changes
are not polled per frame.

## Async and state model

- Network work runs on a tokio runtime owned by the core, never on the render thread.
- Requests carry a generation/epoch; stale responses are dropped.
- Search input is debounced (300 ms) and superseded requests are aborted via
  `UseTask::restart`; stale completions are dropped by its generation guard.
- Frust reactive state holds UI-facing snapshots; core events are the only writers.
- Bounded channels between UI and core; no unbounded queues of progress events.
- Explicit states per screen: `Idle | Loading | Empty | Error(typed) | Ready`.
  (Search currently maps these onto `AsyncValue<SearchPage>` plus query/card
  branches, with no separate home/feed client yet.)

## Playback contract

Platform-neutral types (implemented in `crates/ytm-core/src/playback.rs`):

```rust
pub struct PlaybackSnapshot {
    pub status: PlaybackStatus,      // Idle/Loading/Playing/Paused/Buffering/Ended/Error
    pub current: Option<PlaybackItem>,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub buffered_ms: Option<u64>,
    pub queue: Vec<PlaybackItem>,
    pub current_index: Option<usize>,
    pub repeat: RepeatMode,          // Off/One/All
    pub shuffle: bool,
    pub error: Option<PlaybackError>, // user-safe message + retryable flag
    pub audio_route: Option<String>, // current output device label
}
```

`PlaybackItem` carries id, title, artist, optional album, and optional
duration; `PlaybackSource` adds the resolved stream URL (redacted in `Debug`),
MIME type, and fetching user agent; `PlaybackCommand` carries
`PlayQueue(Vec<PlaybackSource>)`, `Play`, `Pause`,
`SeekTo(u64)`, `Next`, `Previous`, `SetRepeat(RepeatMode)`,
`SetShuffle(bool)`, and `Stop`.

- Android adapter translates commands to Media3 `Player` calls on the service.
- MediaSession metadata: title, artist, album, duration (artwork URI comes with
  the ytm-rs stream adapter).
- Audio focus, noisy-device (`ACTION_AUDIO_BECOMING_NOISY`), headset/Bluetooth
  buttons, and task removal are handled by the service, not the UI. Task
  removal keeps the service alive while the user intends playback (including
  buffering), and pauses/stops it when playback is paused or ended.
- Stream URLs are resolved just-in-time, never logged, and re-resolved on expiry.
- The service persists queue/position; the UI restores from the service snapshot.

### Playback proof of concept (2026-12-20)

- `PlaybackService : MediaSessionService` owns one ExoPlayer configured with
  `USAGE_MEDIA`/`AUDIO_CONTENT_TYPE_MUSIC`, `handleAudioFocus=true`,
  `setHandleAudioBecomingNoisy(true)`, and `WAKE_MODE_LOCAL` (changed to
  `WAKE_MODE_NETWORK` for remote streaming; see below); it builds a
  MediaSession, registers it with `addSession`, and handles explicit intents
  for start/play/pause/seek/next/previous/stop.
- `PlaybackBridge` exposes static JNI methods that post those intents; Kotlin
  reports throttled JSON snapshots back through `PlaybackBridge.nativeOnState`
  on the Android main thread (immediately on player events and every 500 ms
  while playing). Rust decodes them into `PlaybackSnapshot` and writes the
  Frust `RwSignal`; there is no UI polling.
- Manifest adds `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`,
  `WAKE_LOCK`, and `POST_NOTIFICATIONS`; the service is
  `foregroundServiceType="mediaPlayback"`. `MainActivity` requests
  `POST_NOTIFICATIONS` on Android 13+.
- Error mapping converts ExoPlayer error codes to user-safe messages with a
  `retryable` flag, and `AudioDeviceCallback` reports the current output route.
- The service is only started from the foreground UI; transport controls from
  notification/lock screen/media buttons drive the same session.
- The POC used two original synthesized 12 s WAV tones bundled in assets. The
  test queue, generator, and assets were removed after real stream playback was
  connected; `rodio` remains desktop-only and is not used.

### Playback lifetime hardening (2026-12-27)

- `PlaybackService` uses `C.WAKE_MODE_NETWORK`, so remote streams hold both the
  CPU wake lock and the Wi-Fi lock while buffering or playing with the screen
  off. `WAKE_MODE_LOCAL` held only the CPU lock, allowing Wi-Fi power saving to
  stall HLS/progressive streams under lock.
- `PlaybackService.onTaskRemoved` keeps the service alive whenever the player
  is still in `READY` or `BUFFERING` with `playWhenReady = true` and a queued
  item. Media3's default stops the service when `Player.isPlaying` is false,
  which includes transient buffering. Paused, idle, ended, or empty players
  still fall through to Media3's cleanup (pause and `stopSelf`).
- Verification: APK build and host/Android clippy pass; full host tests
  currently fail only on the pre-existing `radio::tests` video-filtering case.
  On-device recents-swipe and screen-lock checks remain pending while no Android
  device is attached.

### Anonymous search-result stream playback (2026-12-20)

- `crates/ytm-core/src/stream.rs` resolves audio for a track id with the
  anonymous visionOS InnerTube `/player` client (plain unciphered URLs),
  falling back to iOS Producer AAC for Made-for-Kids songs. Format selection
  prefers itag 251 (Opus/WebM), then 140/139 (AAC/MP4), and the original audio
  track when dubs exist. `CoreError::Unplayable` carries user-safe errors only;
  URLs stay out of errors, logs, and snapshots.
- Cut-off detection: the resolver probes the last byte of the progressive URL
  with a bounded `Range` request. On HTTP 403 (the anonymous visionOS 1 MiB
  cutoff observed on this network) it fetches the same player response's HLS
  master manifest and selects the itag 234 AAC audio media playlist (preferring
  the original track's `YT-EXT-AUDIO-CONTENT-ID` via `URI`), returning
  `mime_type = "application/x-mpegURL"`; if HLS fails it falls back to iOS
  Producer.
- `app/src/home.rs` owns the reactive real Home feed, restarts on auth epoch
  changes, applies mood-chip params, and pages continuation shelves. Signed-in
  browse requests use the active account session; anonymous sessions use the
  public browse path.
- `app/src/ui/search.rs` makes result rows pressable: tapping resolves the
  track off the UI thread through `PlaybackResolver` and sends a single-item
  `PlayQueue`; the UI shows resolving/error state and highlights the
  selected/current row. Unfiltered search returns mixed tracks and cards;
  album/artist/playlist cards open real collection sessions, and song cards
  resolve directly. Home and Explore use the same target routing and real
  thumbnails. The Now Playing mini bar and full player drive the real
  `PlaybackSnapshot`/commands (including repeat/shuffle via
  `ACTION_SET_REPEAT`/`ACTION_SET_SHUFFLE`).
- `PlaybackService.parseQueueSources` creates per-item `ProgressiveMediaSource`
  or `HlsMediaSource` (pinned `androidx.media3:media3-exoplayer-hls:1.11.0`)
  over a `DefaultHttpDataSource.Factory` using each source's user agent, with
  cross-protocol redirects and 15 s connect / 20 s read timeouts. The service
  remains the playback/queue/position authority.

## Plugin candidates (source-verified in Frust 0.6.9, not device-tested)

| Need | Candidate | Evidence |
|---|---|---|
| Material 3 Expressive UI | `frust-material` | Plugin crate exists; HCT seed colors, shape morphing, icons, Roboto fonts; Apache-2.0 + OFL-1.1 |
| Artwork loading/cache | `frust-network-image` | URL images with memory + disk cache; optional WebP; `frust-paths` for cache dir |
| Keystore storage | `frust-secure-storage` | Manifest describes Keychain/Keystore/keyring backends, optional biometric gate |
| OAuth protocol | `frust-oauth-native` | "Protocol half of a native-app OAuth sign-in"; still needs an Android redirect flow |
| Preferences | `frust-shared-preferences` | Platform key-value plugin |
| Connectivity state | `frust-connectivity` | Network availability and change events |
| Native chrome | `frust-native-widgets` | Real platform tab/navigation bars; the upstream demo shows Android |

Each must pass the Frust maturity gate (build, lifecycle, IME, back, accessibility,
release build) before adoption. Do not add all of them at once.

## Authentication

- Do not port `wry` + `keyring`.
- Investigate a supported native flow (Custom Tabs / App Links redirect) and what
  Google currently permits for this client type.
- Tokens/cookies live in Keystore-backed storage via `frust-secure-storage` if its
  Android path passes the maturity gate; otherwise a small Kotlin bridge.
- Sign-out deletes credentials and cached account-scoped data.
- If no compliant flow exists, ship anonymous browsing/search and document the
  limitation instead of bypassing controls.

## Storage

- App-private storage for cache, lyrics cache, and preferences.
- Injected directory/provider traits in core; no hard-coded desktop paths.
- Artwork cache bounded with eviction (Frust network-image plugin, if verified).
- Downloads are post-MVP and require a scoped-storage design and policy review.

## Error model

- `CoreError` variants: `Network`, `Timeout`, `RateLimited`, `Unauthorized`,
  `NotFound`, `Parse`, `Unavailable`, `Cancelled`, `Internal`.
- UI maps variants to retry affordances; parse errors are not shown as "no results".
- No credentials, cookies, tokens, or full stream URLs in error strings or logs.

## Frust Android device-gate evidence (2026-12-20)

Verified on a physical Lenovo Tab M10 Plus 3rd Gen (`TB125FU`, serial
`HA1NT3H4`, Android 13 / SDK 33, arm64-v8a, 1200x2000 @ 240 dpi, system UI dark
mode); no emulator/system image is installed.

- Debug APK builds, installs (`adb install -r`), and cold-launches; bottom
  navigation, Home → Search action, controlled text field, IME show/hide and
  resize, light/dark toggle, live anonymous search, continuation `Load more`,
  offline error + `Retry` recovery, tab/background state retention, and back at
  root (task moves to background; relaunch resumes `HOT`) all worked.
- `MainActivity` manifest requirements found by the gate:
  `android:launchMode="singleTop"` and `android:configChanges` must include
  `orientation|screenSize|screenLayout|smallestScreenSize|density|layoutDirection`
  (plus `keyboard|keyboardHidden|navigation|uiMode|fontScale`). Without
  `screenLayout`/`smallestScreenSize`/`density`/`layoutDirection`, rotating from
  portrait back to landscape changed `CONFIG_SCREEN_LAYOUT` and Android
  relaunched the activity, resetting app state. With the fix, rotation logs
  only `finishDrawing of orientation change` and retains the same activity/pid
  and UI state.
- Initial theme brightness is pinned in `app!` setup to
  `AppState::dark_mode` (`app::DEFAULT_DARK_MODE`); `frust_material::install()`
  alone followed platform dark mode until the first toggle.
- Logcat: no app crash/panic and no credentials/tokens/stream URLs; non-fatal
  platform `gralloc4` warnings appeared on one frame/resume.
- Playback POC device evidence: Home card played both synthesized tones with
  reactive status/metadata/position/buffered/queue/route updates; Play/Pause,
  Previous/Next, Back/Forward 5 s, and Stop worked from the UI; playback
  continued with the activity backgrounded (`KEYCODE_HOME`, foreground service
  `isForeground=true`) and through screen lock; lock-screen media card showed
  title/artist and working Pause/Play/Next controls; `cmd media_session
  dispatch` media keys drove the same session; taking audio focus with another
  media app paused the ExoPlayer mid-track (state=Paused at 6.794 s), and the
  UI resumed from that position after focus returned; rotation/tab navigation
  while playing retained playback and the live snapshot; Stop removed the
  notification, foreground service, and MediaSession and returned the UI to
  Idle. No `YtmPlaybackBridge` or snapshot errors appeared in logcat.
- Playback POC not exercised on hardware: wired-headset unplug/noisy broadcast
  (the tablet had no headset attached and Android denies shell broadcasts for
  `AUDIO_BECOMING_NOISY`), physical headset/Bluetooth transport buttons (no
  headset or Bluetooth audio device connected), audio-route switching beyond
  the built-in Speaker, and the runtime error/retry UI path (covered by model
  and unit tests, not by corrupting the bundled assets on device).
- Not yet covered: release build/signing, accessibility labels/focus/touch
  targets, large-font/narrow-phone overflow, artwork image loading, list
  performance profiling, nested-screen back behavior, and the ytm-rs stream
  adapter/format matrix.

## Phase 0 gate (what must be true before feature work)

1. `docs/UPSTREAM_AUDIT.md` complete (done, this phase).
2. This architecture reviewed against the real generated Frust project.
3. Frust Android starter builds, installs, and launches on an emulator/device.
4. A Rust function's result is rendered in the Frust UI on the device.
5. Toolchain versions recorded in `docs/BUILDING.md`.

If Frust's Android path cannot satisfy 3–4, stop and write an evidence-based
decision report before changing frameworks.

## Open risks

- Frust alpha: API churn, no partial repaint, single-window back handling.
- Media3 support for the stream formats ytm-rs resolves; needs a format matrix.
- Authentication policy for a third-party YouTube Music client.
- GPL-3.0-only distribution obligations.
- Emulator/system image unavailable in this environment; the physical tablet
  covers the device gate, but release-build and accessibility checks remain.
