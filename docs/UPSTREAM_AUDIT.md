# Upstream audit — ytm-rs

Phase 0 reconnaissance. Every claim below was checked against the pinned clone at
`upstream/ytm-rs`; line references are to that tree.

## Pinned reference

| Item | Value |
|---|---|
| Repository | https://github.com/grapedjuice/ytm-rs |
| Commit | `c6be612f8d112609d61835272cd5d6f148f87767` |
| Branch | `main` |
| `git describe` | `v0.4.3-nightly.20261217.2-6-gc6be612` |
| Package version | `0.4.2` (`Cargo.toml`), edition 2024 |
| License | GPL-3.0-only (`LICENSE`, GNU GPL v3 text; manifest `license = "GPL-3.0-only"`) |
| Working tree | clean (`git status --short` empty) |
| Clone depth | `--depth 50` (history truncated; commit SHA is authoritative) |
| Size | 140,079 lines of Rust under `src/` |

## Shape of the upstream project

- One Cargo package, no `[workspace]`, default binary at `src/main.rs`.
- Desktop application: `eframe`/`egui` 0.37 for all UI; 67 files under `src/`
  reference `egui`/`eframe`.
- Desktop/platform dependencies in the root manifest: `wry` 0.57, `tao` 0.37,
  `tray-icon`, `rfd`, `global-hotkey`, `souvlaki`, `discord-rich-presence`,
  `keyring` (per-OS features), `gtk`/`dbus`/`x11rb` on Linux, `openssl` vendored,
  `openh264` built from source, `wgpu` 30 (opt-in video renderer).
- `build.rs` embeds icons, theme presets, locales and a build-time Last.fm key,
  and adds macOS/Windows link arguments. It is desktop-specific but small.
- CI (`.github/workflows/tests.yml`) runs `cargo test --locked` on Windows, Linux
  and macOS; the Linux job installs ALSA, GTK-3, WebKitGTK 4.1, xdo and
  AppIndicator system libraries. No `tests/` directory: tests are inline
  `#[cfg(test)]` modules.

**Not run locally:** `cargo test --locked` / `cargo tree` for upstream were not
executed in this environment because the desktop build needs system libraries
(ALSA, GTK-3, WebKitGTK, xdo, AppIndicator) and a full desktop toolchain that are
not installed here. This is a recorded gap, not a pass.

## Module classification

Verdicts are about the **code**, not the feature name. "Reusable" means no
desktop/UI dependency was found on inspection; it still needs a crate boundary and
tests before use.

| Capability / module | Reusable as-is | Needs extraction/adaptation | Desktop-only | Evidence / notes |
|---|---|---|---|---|
| API transport — `ytmapi.rs` (922) | — | ✔ | — | InnerTube `WEB_REMIX` transport: request context, signed-in/anonymous headers, visitor data, client version, cookie rotation. Uses `reqwest`, `tokio`, `std::fs` for session persistence and `std::path` data dir. No `egui`. Auth state persistence must be re-pointed at Android Keystore. |
| Catalog parsing — `ytm.rs` (6,122) | — | ✔ | — | Home feed, search, albums, playlists, artists, radio, charts, library edits. `search_songs_page` (l.246), `search_lead` (l.282), `home` (l.25). Depends on `backend::{Collection,...}`, `model::*`, `ytmapi::Api`, `webmusic::Session`; no `egui` in the file, but it is coupled to app-level response types that must be separated. |
| Models — `model.rs` (339) | — | ✔ | — | `Thumb`, `Card`, `Chip`, `Link`, `Shelf`, `ShelfKind`, `Target`, `Track`; serde only, **except** three helpers returning `egui::Rect` (`square_uv` l.13, `wide_uv_for` l.32, `wide_uv` l.46). Replace with a neutral rect type. |
| Feed / home shelves | — | ✔ | — | Part of `ytm.rs` (`home`, `home_more`); parsing is UI-agnostic, rendering is not (egui shelves elsewhere). |
| Authentication — `login.rs` (445) | — | — | ✔ | Opens the real sign-in page in a system WebView via `wry` (WebView2/WKWebView/WebKitGTK), reads session cookies including `SAPISID` (l.17, l.59-68). Requires `tao` window + `tray_icon` menu. Cannot be copied to Android; needs a native Android flow and policy review. |
| Credential storage — `vault.rs` (485) | — | — | ✔ | `keyring` 3.6.3 (`Entry::new`, l.51), OS credential stores; file fallback with platform sealing (`seal`/`unseal`). No Android keyring backend; must be replaced by Keystore-backed storage. |
| Stream resolution — `innertube.rs` (416) | — | ✔ | — | `player` endpoint, `audio_stream`, `ios_producer_audio_stream`, `hls_audio`, `video_stream`, format/bitrate selection. Pure `reqwest`/serde; the *URLs it returns* are policy/format risk, not code risk. |
| Audio buffer — `stream.rs` (2,648) | — | ✔ | — | Parallel, seek-aware HTTP range buffer and HLS segment buffer. Uses `reqwest`/`tokio` but implements `rodio::Source` and depends on `rodio` types; needs a decoder/output-neutral interface on Android. |
| Audio output — `audio.rs` (3,929) | — | — | ✔ | One thread owns a `rodio` output device and `Player`; `AudioHandle`/`AudioStatus`; uses `rodio::cpal` host/device APIs. Android must use Media3/ExoPlayer + MediaSession instead. |
| Queue / playback state — `backend.rs` (7,058) | — | ✔ | — | Tokio runtime plus `Req`/`Resp` crossbeam channels; resolves stream, downloads progressively, builds decoder, hands to audio engine. The orchestration and queue algorithms are portable; the audio hand-off is not. Calls `rodio::Source` seek/sample-rate directly (l.2662, l.2990, l.6065). |
| Lyrics — `lyrics.rs` (3,250) | — | ✔ | — | Better Lyrics SSE providers (TTML/LRC/QRC), LRCLib, YouTube Music lyrics tab, translation/romanization. `reqwest`/`tokio`/serde; no `egui`. Provider endpoints and privacy disclosures must be carried over deliberately. |
| Lyrics cache — `lyrics_cache.rs` (382) | ✔ | — | — | Gzip file per song, LRU cap, "unreadable is a miss". Only `std::fs`/`std::path`; needs an injected cache directory on Android. |
| Preferences / cache clearing — `cache.rs` (312) | — | ✔ | — | Cache folder registry, size/clear helpers take `&egui::Context` for repaint (l.171, l.201); replace with a neutral progress/event hook. |
| Downloads — `downloads.rs` (3,314) | — | ✔ | — | 142 `std::fs` references; tags AAC/Opus/MP3 via `mp4ameta`, `lofty`, `ogg`, `rusty_mp3`; alternative "own sources". Android needs scoped storage/MediaStore and a deliberate decision on codecs and offline policy. |
| Playlists / library | — | ✔ | — | Library and playlist edits live in `ytm.rs`; requires authenticated session and Android-safe token storage. |
| Video / media — `video.rs`, `hls.rs` (437), `media.rs` (540), `openh264` | — | ✔ | — | H.264 video path built from source, MPEG-TS reader, `wgpu` renderer. Not needed for an audio-first MVP; codec/licensing review required before any reuse. |
| Desktop integrations — `tray.rs`, `hotkeys.rs`, `discord.rs`, `autostart.rs`, `awake.rs`, `dock_icon.rs`, `macos.rs`, `fullscreen.rs`, `rtss.rs` | — | — | ✔ | Tray menus, global hotkeys, Discord RPC, autostart, keep-awake, Dock/macOS and RTSS hooks. Excluded from the Android graph. |
| JS / yt-dlp / challenge — `node.rs`, `ytdlp.rs`, `jsc.rs`, `turnstile.rs`, `assets/ejs/*` (2,808 lines combined with `recognize/`) | — | — | ✔* | Downloads Node.js, runs yt-dlp, `rquickjs` scripts and a Turnstile/consent solver. Not acceptable on Android for MVP: process execution, binary downloads, policy risk. Exclude unless a documented, permitted need appears. |
| Recognize / Sing / AirPlay / Chromecast / Jam / Spotify transfer — `recognize/`, `sing/`, `airplay/`, `chromecast.rs`, `jam.rs`, `transfer/` | — | — | ✔ | Desktop-only or post-MVP features with large dependency tails (ONNX Runtime, mDNS, SRP, WebSocket relay). Out of scope for the first release. |
| i18n — `locales/`, `i18n.rs` | ✔ | — | — | `fluent-templates` + `sys-locale`; locale data is plain Fluent files. Can be reused with a Frust-side locale source. |
| SponsorBlock — `sponsorblock.rs` (67) | ✔ | — | — | Small pure hashing/lookup helper; endpoint privacy note required. |
| Privacy disclosures — `PRIVACY.md` | ✔ | — | — | Documents every endpoint (YouTube/Google, lyrics services, Translate, SponsorBlock, Last.fm, ListenBrainz, Spotify, jam relay, Shazam, GitHub, Discord, LAN speakers). Reuse as the basis for the Android privacy document. |

## Dependency reality for an Android target

The root `Cargo.toml` is the main obstacle, not the module code: it unconditionally
pulls `eframe`, `egui`, `rodio`, `wry`, `tao`, `tray-icon`, `rfd`, `global-hotkey`,
`souvlaki`, `discord-rich-presence`, `keyring`, `gtk`, `dbus`, `openh264` and
`wgpu`. Copying `src/` into the Android crate would drag that graph in.

The extraction therefore starts from a **new crate with an explicit dependency
list** (`reqwest`, `tokio`, `serde`, `serde_json`, `anyhow`, `url`), importing
individual upstream files and pruning UI/desktop calls — not from copying the
manifest.

## Smallest credible vertical slice (proposed)

1. `crates/ytm-core`: `model.rs` (egui helpers replaced), `ytmapi.rs` transport
   with an injectable session/token store, and the anonymous search path from
   `ytm.rs` (`search_songs_page` / `search_lead`).
2. A Frust screen that calls `search(query)` off the UI thread and renders typed
   results.
3. No authentication in the slice: anonymous InnerTube search is enough to prove
   the pipeline without touching credentials or stream URLs.

## Implemented extraction ledger (as of 2026-12-20)

- `crates/ytm-core/src/model.rs` ← `ytm-rs/src/model.rs`; `egui` rect types
  replaced with `UvRect`.
- `crates/ytm-core/src/locale.rs` ← `ytm-rs/src/locale.rs` (unchanged data).
- `crates/ytm-core/src/search.rs` ← anonymous search parts of
  `ytm-rs/src/ytm.rs`; signed-in/library scope removed.
- `crates/ytm-core/src/transport.rs` ← `ytm-rs/src/ytmapi.rs`; HTTP and state
  persistence injected through `HttpTransport`/`StateStore`; signed-in/cookie
  rotation/desktop paths omitted; added `post_inner`, `get_text`, and
  `probe_range` helpers.
- `crates/ytm-core/src/stream.rs` ← `ytm-rs/src/innertube.rs` and upstream
  `hls_audio`/`hls_audio_playlist`/`visionos_hls`; adapted to the injectable
  transport, added cut-off range probe and safe redaction/errors; video,
  downloads, loudness, and signed-in Premium paths omitted.
- `crates/ytm-core/src/playback.rs` is Android-boundary-specific, not copied
  from upstream `backend.rs`.
- Upstream `ytm-rs/src/stream.rs` (2,648 lines) is not ported: Android playback
  is owned by the Kotlin Media3 service.

## Risks carried forward

- Upstream `ytm.rs` couples parsing to app-level `backend` types; extraction needs a
  seam, not a file copy.
- `stream.rs` is written against `rodio::Source`; Android playback must not reuse it
  blindly.
- Auth (`wry` + `keyring`) has no Android equivalent; sign-in is a separate,
  policy-sensitive work item.
- `yt-dlp`/Node/Turnstile paths must not ship in the APK.
- GPL-3.0-only applies to the whole derived application; distribution obligations
  (source availability) must be planned before any release.
