# Test plan

Status: draft. Host tests, the first physical-device maturity-gate run, the
playback proof-of-concept device check, anonymous search-result playback
executed on 2026-12-20, and the Claude UI port host/desktop checks executed on
2026-12-21; results are recorded in `STATUS.md` and below. Items not yet run are
marked pending.

## Rust

- Unit tests for extracted models, parsers, queue logic, and transformations.
- Fixture-based network tests: no ordinary unit test calls live YouTube endpoints.
- Error-path tests: malformed JSON, missing fields, expired URLs, cancellation.
- Playback model tests in `ytm-core`: snapshot JSON round-trip, optional fields,
  malformed JSON, error retryability, playback queue encoding/redaction, and
  typed command values.
- Stream resolver fixture tests (`crates/ytm-core/tests/stream_flow.rs`):
  visionOS request shape and original-track preference, iOS Producer fallback,
  safe refusal errors, HTTP failure, cut-off range probe, and HLS audio media
  playlist selection/resolution.
- Playback UI/bridge host tests in `app`: command forwarding (including
  repeat/shuffle), backend failure → retryable error snapshot, service snapshot
  updates the reactive signal, `Player` snapshot sync and transport command
  mapping, `AppState` tab/page/sheet/back/query navigation, search-row tap →
  resolve → play-queue, unplayable track → error without a command, and
  headless `Tester` tests that mount the new `ui::root` shell for the real
  search field, fixture rows, resolving/error states and `Load more` paging.
- Gates: `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  `cargo test --locked --workspace`.
- Android target check with the pinned toolchain and ABI(s):
  `cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings`.
- Host headless UI tests use `frust::testing::Tester` with fixture transports
  for input, debounce/cancellation, loading/error/ready states and paging; they
  are host evidence only and do not replace the device gate below.
- Desktop preview smoke (`cargo run -p ytm_android` on an X11 host, screenshots
  via `xwd`/`ffmpeg`) checks layout/visual parity with the Claude prototype and
  live anonymous search rows; desktop playback is intentionally unavailable
  (no Media3), so playback and new repeat/shuffle controls still require the
  Android device gate.

## Frust maturity gate (before feature work)

Run on emulator and, when available, a physical device:

| Area | Check | First run (2026-12-20, physical `TB125FU`, Android 13) |
|---|---|---|
| Build/install | debug APK builds, installs, launches | **pass** — debug APK built, `adb install -r` Success, cold launch 696 ms |
| Lifecycle | background/foreground, state retention, activity recreation | **pass** — `KEYCODE_HOME` → `am start -W` HOT retains state; back at root backgrounds task and relaunch resumes HOT; rotation retains state after manifest fix (no activity relaunch) |
| Navigation | back gesture/button, nested screens | **partial** — bottom tabs and Home → Search pass; back at root backgrounds task; no nested screens exist yet |
| Input | text field, IME show/hide, keyboard resize | **pass** — focus opens IME, typing updates results, back hides IME, content resizes; minor: IME reappears on resume while field focused |
| Lists | long scroll performance, stable item identity | **partial** — scrolled 20-row results, `Load more` appended a row; long-scroll profiling pending |
| Images | artwork load, cache hit, failure fallback | **pending** — no artwork UI yet |
| Accessibility | labels, focus order, touch target size | **pending** |
| Network | permission, request success/failure, offline | **pass** — INTERNET permission; live searches return 20 rows; offline error card; Retry recovers after reconnect |
| Crash/logs | logcat clean on launch; release build launches | **partial** — no FATAL/panic or sensitive log strings; non-fatal platform `gralloc4` warnings; release build not run/signed |

## Android integration

Playback proof-of-concept run on physical `HA1NT3H4` (Lenovo `TB125FU`, Android
13 / SDK 33) on 2026-12-20 using the two original synthesized WAV assets
(`NOTICE.md`); no ytm-rs stream URL was involved.

| Check | Result |
|---|---|
| Foreground media service + notification | **pass** — Media3 `MediaSessionService` starts foreground (`isForeground=true`, notification id 1001), with `POST_NOTIFICATIONS` requested on Android 13+ |
| MediaSession metadata + controls | **pass** — `dumpsys media_session` reports title/artist/album, playing/paused states, position, buffered position, queue size; `cmd media_session dispatch` play/pause/next/previous drove the session |
| Lock-screen metadata + controls | **pass** — screen lock shows media card with title/artist and Previous/Next/Pause-Play; playback advanced while locked; tapping Pause/Play/Next changed session state |
| Background playback | **pass** — `KEYCODE_HOME` leaves foreground service playing; position extrapolated/advanced continuously; activity resume reflects live state |
| UI controls | **pass** — Play test audio, Play/Pause, Previous/Next, Back/Forward 5 s, and Stop all drove the service; UI showed status, title/metadata, position/duration, buffered, queue index/repeat/shuffle, and `Audio output: Speaker` |
| Audio focus loss | **pass** — starting another media app's local audio (Google Files audio preview) moved focus to it; our ExoPlayer paused mid-track (state=2 at 6.794 s); after returning, UI showed Paused at 0:06/0:12 and Play resumed from that position |
| Noisy unplug | **not exercised** — ExoPlayer configured with `setHandleAudioBecomingNoisy(true)`; no wired headset attached, and shell `am broadcast` of `AUDIO_BECOMING_NOISY` is denied by Android (`SecurityException`) |
| Headset/Bluetooth controls | **partial** — media-key dispatch via `cmd media_session dispatch` passed; no physical headset or Bluetooth audio device connected for hardware-button test |
| Audio route changes | **partial** — current output reported as `Speaker`; `AudioDeviceCallback` registered, but no second output device to switch to |
| Activity recreation/navigation/rotation | **pass** — tab switch, portrait ↔ landscape rotation, and background/resume during playback kept playback running and the UI snapshot live |
| Clean stop | **pass** — Stop released MediaSession/ExoPlayer, removed foreground notification and service, and UI returned to Idle |
| Error + retryability | **partial** — model/mapping and UI error snapshot covered by host tests; runtime error path not forced on device |
| Log hygiene | **pass** — no `YtmPlaybackBridge`/snapshot errors, `FATAL EXCEPTION`, panic, or credential/stream URL log strings observed |
| Network loss/recovery during playback | **pending** — playing real streams now, but network loss was not forced |
| Search-result stream playback | **pass** — live anonymous search row tap resolved and played `Blinding Lights` (The Weeknd) through HLS AAC past the 1 MiB progressive cutoff; position/buffered/metadata advanced; a second row replaced the track; seeking, background/lock-screen, notification, and Stop verified; zero stream URL log strings |
| Token persistence/sign-out | **pending** — account flow not implemented |
| App upgrade preserving user data | **pending** — no persistent user data yet |

### Playback lifetime hardening (2026-12-27)

| Check | Result |
|---|---|
| Lock screen with remote stream past read timeout | **pending** — no device attached; `WAKE_MODE_NETWORK` configured |
| Recents swipe while playing | **pending** — no device attached; `onTaskRemoved` keeps playback intent |
| Recents swipe while buffering | **pending** — no device attached |
| Recents swipe while paused/finished removes service | **pending** — no device attached |
| OEM foreground-service/battery killer | **pending** — distinguish with device logs if lock playback still stops |

## UI acceptance

- Compare screenshots against the M3E Canvas design in `design/` (the current
  shell implements the Claude prototype imported on 2026-12-21; M3E Canvas
  export remains pending).
- Every visible control performs a real action or shows an explicit
  placeholder/not-connected notice (sample shelves, lyrics, radio, queue
  insertion, downloads, sign-in, jams).
- Every screen has loading, empty, error, and success states where data is
  connected (search already does).
- Overflow/clipping checks on narrow phones and large font settings.
- Android device smoke of the current shell is pending (APK built, no device
  attached on 2026-12-21; desktop preview passed).

## Release gate

- All required tests pass.
- APK installs and launches on a physical device.
- Search and playback work against the real integration.
- Background playback and media controls work.
- No critical crash or data-loss issue open.
- Privacy/licensing notes present; release build reproducible; limitations documented.
