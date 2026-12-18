# Notes for coding agents

Read the full implementation guide (`ytm-rs-android-agent-guide.md`) before changing
anything. This file is the short version.

## Non-negotiables

1. Inspect real sources and docs; do not infer portability from module names.
2. Never modify `upstream/ytm-rs` in place. It is a read-only reference clone.
3. Keep the app buildable at every milestone; small commits with descriptive messages.
4. Do not claim a feature works from compilation alone. Record what was actually run.
5. Never request, print, commit, or log credentials, cookies, tokens, or stream URLs.
6. Do not bypass authentication, DRM, paywalls, or rate limits.
7. Preserve GPL-3.0-only obligations and upstream attribution.
8. Pin Frust and plugin versions exactly; commit `Cargo.lock`.
9. Update `STATUS.md` after each milestone with commands run and pass/fail results.
10. Ask the user only for credentials/consent, paid services, material scope changes,
    legal blockers, destructive actions, publishing, or signing keys.

## Phase order

0. Repository reconnaissance + `docs/UPSTREAM_AUDIT.md` +
   `docs/ANDROID_ARCHITECTURE.md` + Frust Android hello-world + Rust-to-UI data flow.
1. Architecture and project structure.
2. M3E Canvas design (`design/`).
3. Frust Android foundation and maturity gate.
4. Extract/adapt ytm-rs logic.
5. Audio playback proof of concept (Media3/MediaSession, background, lock screen).
6. MVP vertical slices, in order.

## Quality gates

- `cargo fmt --check`
- `cargo clippy --locked --all-targets -- -D warnings` (where applicable)
- `cargo test --locked`
- Android target build with the exact Frust toolchain
- Emulator/device smoke test for any UI or playback claim
