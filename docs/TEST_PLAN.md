# Test plan

Status: draft. No test below has been executed on Android yet; results are recorded in
`STATUS.md` as they happen.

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

| Area | Check |
|---|---|
| Build/install | debug APK builds, installs, launches |
| Lifecycle | background/foreground, state retention, activity recreation |
| Navigation | back gesture/button, nested screens |
| Input | text field, IME show/hide, keyboard resize |
| Lists | long scroll performance, stable item identity |
| Images | artwork load, cache hit, failure fallback |
| Accessibility | labels, focus order, touch target size |
| Network | permission, request success/failure, offline |
| Crash/logs | logcat clean on launch; release build launches |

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
