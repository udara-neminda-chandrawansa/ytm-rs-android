# Decision log

Template:

```
Decision:
Date:
Context:
Options considered:
Chosen option:
Evidence:
Trade-offs:
Revisit when:
```

---

## D-001 — UI framework: Frust (provisional)

Decision: Build the Android UI with Frust.
Date: 2026-12-18
Context: The product needs a Rust-native, mobile-first UI that can call a shared
Rust core in-process and ship to Android.
Options considered: Frust; native Kotlin/Compose with a Rust core over JNI; Flutter
or React Native with a Rust core; other Rust UI toolkits.
Chosen option: Frust, subject to the Android maturity gate in
`docs/ANDROID_ARCHITECTURE.md`.
Evidence: Frust 0.6.9 is on crates.io; upstream documents Android support, a
wgpu renderer, Material 3 plugin (`frust-material`), and a thin Kotlin host entry
point. Upstream is explicitly pre-1.0 alpha.
Trade-offs: Alpha API churn; no partial repaint; single-window back handling.
Revisit when: The Android hello-world or playback proof of concept fails, or a
critical capability is missing after the maturity gate.

## D-002 — M3E Canvas is a design tool only

Decision: Use M3E Canvas to produce the visual specification; never ship it.
Date: 2026-12-18
Context: The guide requires a consistent Material 3 Expressive design before the
full UI.
Options considered: M3E Canvas export; hand-written spec; Figma.
Chosen option: M3E Canvas, with exported files and screenshots under `design/`.
Evidence: Upstream describes it as a browser-based sketcher/prototyping tool with
export and an optional MCP server; it is not a runtime framework.
Trade-offs: An extra tool in the loop; exports are documentation, not code.
Revisit when: Canvas export format or MCP setup changes.

## D-003 — ytm-rs is a desktop app whose logic must be extracted

Decision: Treat `ytm-rs` as a source of portable logic, not as a backend crate.
Date: 2026-12-18
Context: Upstream is a single desktop package with `egui`/`eframe`, `rodio`,
`wry`, `tao`, tray/hotkey/presence integrations and platform-specific keyrings.
Options considered: Depend on upstream as a crate; copy the whole `src/`; extract
selected modules into a new crate with an explicit dependency list.
Chosen option: Extract selected modules into `crates/ytm-core` behind a typed
interface; keep upstream unmodified.
Evidence: `docs/UPSTREAM_AUDIT.md`; root manifest pulls desktop-only dependencies;
67 files reference egui.
Trade-offs: Ongoing divergence from upstream; extraction work; GPL obligations.
Revisit when: Upstream publishes a reusable library/API crate, or a module proves
inseparable from desktop code.

## D-004 — Android-native media playback

Decision: Use Android Media3/ExoPlayer + MediaSessionService for playback.
Date: 2026-12-18
Context: Background audio, lock-screen and notification controls must be reliable.
Options considered: `rodio` on Android; Frust video-player plugin; Android Media3
service with a Rust adapter.
Chosen option: Media3 service is authoritative; Rust sends typed commands and
receives state events.
Evidence: Upstream `audio.rs` is built around a `rodio` output device thread, which
is a desktop playback model; the guide requires background/lock-screen behavior
that a UI-process audio thread does not provide.
Trade-offs: Kotlin/platform glue; a JNI boundary; format support must be verified.
Revisit when: The playback proof of concept shows Media3 cannot play the resolved
streams, or Frust ships an equivalent background media service.

## D-005 — Separate repository, upstream untouched

Decision: The Android port lives in this repository; `upstream/ytm-rs` is read-only.
Date: 2026-12-18
Context: The guide forbids modifying the upstream clone in place and requires a
separate repository/worktree.
Options considered: Fork and restructure upstream; separate repo with vendored
modules; git submodule of upstream.
Chosen option: Separate repo, reference clones under gitignored `upstream/`,
deliberate file-level import with attribution.
Evidence: `upstream/` is gitignored; upstream clone has a clean working tree.
Trade-offs: Manual tracking of upstream changes.
Revisit when: Upstream accepts shared refactors upstream-first.

## D-006 — License: GPL-3.0-only

Decision: The application is distributed under GPL-3.0-only.
Date: 2026-12-18
Context: Reusing ytm-rs code (GPL-3.0-only) makes the derived work GPL.
Options considered: GPL-3.0-only; a permissive license with clean-room rewrite.
Chosen option: GPL-3.0-only, with `NOTICE.md` attribution.
Evidence: Upstream `Cargo.toml` `license = "GPL-3.0-only"` and `LICENSE`.
Trade-offs: Distribution must provide corresponding source; store listing
obligations apply.
Revisit when: The project stops reusing upstream code.

## D-007 — Pin the toolchain

Decision: Pin Rust 1.100.0 and Frust/plugin versions exactly; commit `Cargo.lock`.
Date: 2026-12-18
Context: Frust is pre-1.0 and patch releases can break APIs; the guide requires
exact pins.
Options considered: Track latest; pin exact versions; pin a git revision.
Chosen option: `rust-toolchain.toml` at 1.100.0 (the version Frust 0.6.9 builds
with), `frust-ui = "=0.6.9"` and exact plugin versions, committed `Cargo.lock`.
Evidence: Upstream `rust-toolchain.toml`; README warning about 0.x breakage.
Trade-offs: Manual upgrades and a full Android smoke test per bump.
Revisit when: A security or platform fix requires an upgrade.


## D-008 — Cargo workspace with a portable core crate

Decision: Use a root Cargo workspace with members `app` and `crates/ytm-core`,
one shared `Cargo.lock`, and workspace-level build profiles.
Date: 2026-12-20
Context: The Android app needs shared Rust logic that must also be testable on
the host without the Frust/Android dependency graph.
Options considered: keep `app/` standalone and path-depend into `crates/`; make
a root workspace; fold all modules into `app/`.
Chosen option: Root workspace; portable logic lives in `crates/ytm-core` with
explicit dependencies only; Android/Frust glue stays in `app/`.
Evidence: Workspace conversion keeps `frust build apk` working from `app/` while
allowing `cargo test -p ytm-core` on the host.
Trade-offs: `app/.cargo/config.toml` is read only when Cargo runs from `app/`;
Android-target clippy/test need `cargo ndk` or NDK `CC_*` variables.
Revisit when: the workspace grows to multiple app binaries or independent
release cadences.

## D-009 — TLS stack for the core transport

Decision: Use `reqwest` with `rustls` and the `ring` provider plus bundled
`webpki-roots` in `crates/ytm-core`.
Date: 2026-12-20
Context: Android builds should share Frust's network-image TLS choices and avoid
a native OpenSSL/CMake/aws-lc-rs dependency.
Options considered: default reqwest (native-tls/aws-lc-rs); rustls with ring and
webpki roots (matching `frust-network-image`).
Chosen option: `reqwest` default features off, `rustls-no-provider`, `http2`,
`json`; configure a `rustls::ClientConfig` with ring + webpki roots and inject
it via `use_preconfigured_tls`.
Evidence: `frust-network-image`'s `ReqwestFetcher` builds the same stack; host
and Android-target checks pass with it.
Trade-offs: Ring's provider is marked deprecated in newer rustls releases due
to post-quantum key exchange; pinned dependency versions and a documented
`#[allow(deprecated)]` keep the choice explicit until upgraded.
Revisit when: Frust's network plugin moves TLS providers or depends on platform
verification.
