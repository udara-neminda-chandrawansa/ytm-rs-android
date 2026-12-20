# Test plan

Status: draft. Host tests and the first physical-device maturity-gate run
executed on 2026-12-20; results are recorded in `STATUS.md` and below. Items
not yet run are marked pending.

## Rust

- Unit tests for extracted models, parsers, queue logic, and transformations.
- Fixture-based network tests: no ordinary unit test calls live YouTube endpoints.
- Error-path tests: malformed JSON, missing fields, expired URLs, cancellation.
- Gates: `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  `cargo test --locked --workspace`.
- Android target check with the pinned toolchain and ABI(s):
  `cargo ndk -t arm64-v8a --platform 29 clippy --locked --workspace --all-targets -- -D warnings`.
- Host headless UI tests use `frust::testing::Tester` with fixture transports
  for input, debounce/cancellation, loading/error/ready states and paging; they
  are host evidence only and do not replace the device gate below.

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

- MediaSession + notification controls (play/pause/next/previous).
- Lock-screen metadata and controls.
- Audio focus loss/regain; headphone unplug; Bluetooth controls.
- Network loss and recovery during playback.
- Token persistence and sign-out.
- Rotation/window sizes, font scale, dark/light theme.
- App upgrade preserving user data.

## UI acceptance

- Compare screenshots against the M3E Canvas design in `design/`.
- Every visible control performs a real action.
- Every screen has loading, empty, error, and success states.
- Overflow/clipping checks on narrow phones and large font settings.

## Release gate

- All required tests pass.
- APK installs and launches on a physical device.
- Search and playback work against the real integration.
- Background playback and media controls work.
- No critical crash or data-loss issue open.
- Privacy/licensing notes present; release build reproducible; limitations documented.
