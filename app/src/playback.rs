//! UI-side playback session and the Rust half of the Android playback bridge.
//!
//! The Android media service is the authoritative playback owner. This module
//! keeps a reactive snapshot for the Frust UI, sends typed commands to the
//! platform adapter, and receives throttled snapshot callbacks over JNI. On
//! non-Android hosts the default backend reports a typed unavailable error so
//! desktop previews and headless tests never pretend playback works.

use std::cell::RefCell;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use frust::{AsyncValue, Get, GetUntracked, RwSignal, Set, UseTask, use_task};
use ytm_core::{
    CoreError, PlaybackCommand, PlaybackError, PlaybackSnapshot, PlaybackSource, PlaybackStatus,
    Track, resolve_audio_stream,
};

use crate::api::ApiProvider;

/// Platform adapter that executes playback commands.
pub trait PlaybackBackend: Send + Sync {
    /// Send one typed command; the authoritative state arrives asynchronously
    /// through snapshot callbacks.
    fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError>;
}

/// Last snapshot received from the platform service, kept across a normal
/// Frust root recreation in the same process so the UI starts from the
/// service's state instead of flashing Idle.
static LAST_SNAPSHOT: OnceLock<Mutex<PlaybackSnapshot>> = OnceLock::new();

thread_local! {
    /// The live UI signal, written from the Android main thread (the same
    /// thread as the Frust UI thread). `None` until a root initializes it or
    /// after the session is dropped.
    static UI_SIGNAL: RefCell<Option<RwSignal<PlaybackSnapshot>>> = const { RefCell::new(None) };
}

fn snapshot_cache() -> &'static Mutex<PlaybackSnapshot> {
    LAST_SNAPSHOT.get_or_init(|| Mutex::new(PlaybackSnapshot::default()))
}

/// Current process-cached snapshot, or Idle before the service reports.
pub fn current_snapshot() -> PlaybackSnapshot {
    snapshot_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Apply a snapshot received from the Android media service.
///
/// The callback runs on the Android main thread, so writing the reactive signal
/// there schedules a normal Frust rebuild without polling. On non-Android
/// hosts the JNI callback does not exist, so this is only called by tests.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn update_from_service(snapshot: PlaybackSnapshot) {
    *snapshot_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = snapshot.clone();
    UI_SIGNAL.with(|slot| {
        if let Some(signal) = *slot.borrow() {
            signal.set(snapshot);
        }
    });
}

/// Cloneable sender to the authoritative playback service that also records
/// command-send failures in the shared snapshot signal.
#[derive(Clone)]
pub(crate) struct CommandSender {
    signal: RwSignal<PlaybackSnapshot>,
    backend: Arc<dyn PlaybackBackend>,
}

impl CommandSender {
    pub(crate) fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError> {
        self.backend.send(command)
    }

    pub(crate) fn command(&self, command: PlaybackCommand) {
        if let Err(error) = self.send(command) {
            self.report_error(error);
        }
    }

    fn report_error(&self, error: PlaybackError) {
        let mut snapshot = self.signal.get_untracked();
        snapshot.status = PlaybackStatus::Error;
        snapshot.error = Some(error);
        self.signal.set(snapshot);
    }
}

/// Owns the UI-facing playback snapshot signal and command backend.
pub struct PlaybackSession {
    signal: RwSignal<PlaybackSnapshot>,
    sender: CommandSender,
}

impl PlaybackSession {
    /// Start the production session with the platform backend.
    pub fn start() -> Self {
        Self::start_with(default_backend(), current_snapshot())
    }

    /// Start with an injected backend and initial snapshot (tests/desktop).
    pub fn start_with(backend: Arc<dyn PlaybackBackend>, initial: PlaybackSnapshot) -> Self {
        let signal = RwSignal::new(initial);
        UI_SIGNAL.with(|slot| *slot.borrow_mut() = Some(signal));
        Self {
            signal,
            sender: CommandSender { signal, backend },
        }
    }

    /// Read the current snapshot reactively from `build`.
    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.signal.get()
    }

    /// Send a typed command to the authoritative service.
    pub fn command(&self, command: PlaybackCommand) {
        self.sender.command(command);
    }

    /// Cloneable sender for the stream-resolution task.
    pub(crate) fn command_sender(&self) -> CommandSender {
        self.sender.clone()
    }
}

/// Result of resolving one search-result track for playback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTrack {
    pub id: String,
    pub title: String,
}

/// Failure while resolving a track or handing it to the playback service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolveError {
    Core(CoreError),
    Playback(PlaybackError),
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResolveError::Core(err) => write!(f, "{err}"),
            ResolveError::Playback(err) => write!(f, "{}", err.message),
        }
    }
}

impl std::error::Error for ResolveError {}

impl From<CoreError> for ResolveError {
    fn from(err: CoreError) -> Self {
        Self::Core(err)
    }
}

impl From<PlaybackError> for ResolveError {
    fn from(err: PlaybackError) -> Self {
        Self::Playback(err)
    }
}

/// Off-thread task that resolves a tapped search-result track's stream and
/// sends it to the authoritative playback service.
pub struct PlaybackResolver {
    request: RwSignal<Option<Track>>,
    task: UseTask<Option<ResolvedTrack>>,
}

impl PlaybackResolver {
    pub(crate) fn start(api: ApiProvider, commands: CommandSender) -> Self {
        let request = RwSignal::new(None::<Track>);
        let request_for_task = request;
        let task = use_task(move || {
            let track = request_for_task.get_untracked();
            let api = api.clone();
            let commands = commands.clone();
            async move {
                let Some(track) = track else {
                    return Ok::<Option<ResolvedTrack>, ResolveError>(None);
                };
                let api = api.get()?;
                let stream = resolve_audio_stream(&api, &track.id).await?;
                let source = PlaybackSource::from_track(&track, stream);
                let resolved = ResolvedTrack {
                    id: track.id.clone(),
                    title: track.title.clone(),
                };
                commands.send(PlaybackCommand::PlayQueue(vec![source]))?;
                Ok(Some(resolved))
            }
        });
        Self { request, task }
    }

    /// Current resolution state, read reactively from `build`.
    pub fn state(&self) -> AsyncValue<Option<ResolvedTrack>> {
        self.task.signal().get()
    }

    /// The track most recently requested (shown while resolving/on retry).
    pub fn current_track(&self) -> Option<Track> {
        self.request.get()
    }

    /// Resolve `track` and send it to the playback service. A newer call
    /// cancels the in-flight resolution.
    pub fn play(&self, track: Track) {
        self.request.set(Some(track));
        self.task.restart();
    }

    /// Retry the most recently requested track after an error.
    pub fn retry(&self) {
        if self.request.get_untracked().is_some() {
            self.task.restart();
        }
    }
}

impl Drop for PlaybackSession {
    fn drop(&mut self) {
        let signal = self.signal;
        let _ = UI_SIGNAL.try_with(|slot| {
            let mut slot = slot.borrow_mut();
            if *slot == Some(signal) {
                *slot = None;
            }
        });
    }
}

fn default_backend() -> Arc<dyn PlaybackBackend> {
    #[cfg(target_os = "android")]
    {
        Arc::new(android::AndroidPlaybackBackend)
    }
    #[cfg(not(target_os = "android"))]
    {
        Arc::new(UnavailableBackend)
    }
}

/// Host/desktop fallback: playback is an Android integration for now.
#[cfg(not(target_os = "android"))]
struct UnavailableBackend;

#[cfg(not(target_os = "android"))]
impl PlaybackBackend for UnavailableBackend {
    fn send(&self, _command: PlaybackCommand) -> Result<(), PlaybackError> {
        Err(PlaybackError {
            message: "Playback is only available on Android in this milestone".to_string(),
            retryable: false,
        })
    }
}

#[cfg(target_os = "android")]
mod android {
    use std::sync::OnceLock;

    use jni::Env;
    use jni::errors::LogErrorAndDefault;
    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::refs::Global;
    use jni::{EnvUnowned, jni_sig, jni_str};
    use ytm_core::{PlaybackCommand, PlaybackError, PlaybackSnapshot, encode_play_queue};

    use super::{PlaybackBackend, update_from_service};

    const HOST_CLASS_BINARY: &str = "dev.ytmrs.ytm_android.PlaybackBridge";
    const OK: i32 = 0;
    const ERROR_NOT_RUNNING: i32 = -2;
    const ERROR_INVALID_QUEUE: i32 = -3;

    static HOST_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

    pub(super) struct AndroidPlaybackBackend;

    impl PlaybackBackend for AndroidPlaybackBackend {
        fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError> {
            let queue_json = match &command {
                PlaybackCommand::PlayQueue(items)
                | PlaybackCommand::InsertNext(items)
                | PlaybackCommand::AppendToQueue(items) => {
                    Some(encode_play_queue(items).map_err(|_| PlaybackError {
                        message: "Playback queue could not be prepared".to_string(),
                        retryable: false,
                    })?)
                }
                _ => None,
            };
            let code = with_host(|env, class, context| {
                run_jni(env, "PlaybackBridge", |env| {
                    let context_arg = JValue::Object(context);
                    match &command {
                        PlaybackCommand::PlayQueue(_) => {
                            let payload = env.new_string(queue_json.as_deref().unwrap_or("[]"))?;
                            env.call_static_method(
                                class,
                                jni_str!("playQueue"),
                                jni_sig!("(Landroid/content/Context;Ljava/lang/String;)I"),
                                &[context_arg, JValue::Object(&payload)],
                            )?
                            .i()
                        }
                        PlaybackCommand::InsertNext(_) => {
                            let payload = env.new_string(queue_json.as_deref().unwrap_or("[]"))?;
                            env.call_static_method(
                                class,
                                jni_str!("insertNext"),
                                jni_sig!("(Landroid/content/Context;Ljava/lang/String;)I"),
                                &[context_arg, JValue::Object(&payload)],
                            )?
                            .i()
                        }
                        PlaybackCommand::AppendToQueue(_) => {
                            let payload = env.new_string(queue_json.as_deref().unwrap_or("[]"))?;
                            env.call_static_method(
                                class,
                                jni_str!("appendToQueue"),
                                jni_sig!("(Landroid/content/Context;Ljava/lang/String;)I"),
                                &[context_arg, JValue::Object(&payload)],
                            )?
                            .i()
                        }
                        PlaybackCommand::JumpTo(index) => {
                            let index = i32::try_from(*index).unwrap_or(i32::MAX);
                            env.call_static_method(
                                class,
                                jni_str!("jumpTo"),
                                jni_sig!("(Landroid/content/Context;I)I"),
                                &[context_arg, JValue::Int(index)],
                            )?
                            .i()
                        }
                        PlaybackCommand::Play => env
                            .call_static_method(
                                class,
                                jni_str!("play"),
                                jni_sig!("(Landroid/content/Context;)I"),
                                &[context_arg],
                            )?
                            .i(),
                        PlaybackCommand::Pause => env
                            .call_static_method(
                                class,
                                jni_str!("pause"),
                                jni_sig!("(Landroid/content/Context;)I"),
                                &[context_arg],
                            )?
                            .i(),
                        PlaybackCommand::SeekTo(position_ms) => {
                            let position = i64::try_from(*position_ms).unwrap_or(i64::MAX);
                            env.call_static_method(
                                class,
                                jni_str!("seekTo"),
                                jni_sig!("(Landroid/content/Context;J)I"),
                                &[context_arg, JValue::Long(position)],
                            )?
                            .i()
                        }
                        PlaybackCommand::Next => env
                            .call_static_method(
                                class,
                                jni_str!("next"),
                                jni_sig!("(Landroid/content/Context;)I"),
                                &[context_arg],
                            )?
                            .i(),
                        PlaybackCommand::Previous => env
                            .call_static_method(
                                class,
                                jni_str!("previous"),
                                jni_sig!("(Landroid/content/Context;)I"),
                                &[context_arg],
                            )?
                            .i(),
                        PlaybackCommand::SetRepeat(mode) => {
                            let mode = match mode {
                                ytm_core::RepeatMode::Off => 0,
                                ytm_core::RepeatMode::One => 1,
                                ytm_core::RepeatMode::All => 2,
                            };
                            env.call_static_method(
                                class,
                                jni_str!("setRepeat"),
                                jni_sig!("(Landroid/content/Context;I)I"),
                                &[context_arg, JValue::Int(mode)],
                            )?
                            .i()
                        }
                        PlaybackCommand::SetShuffle(enabled) => env
                            .call_static_method(
                                class,
                                jni_str!("setShuffle"),
                                jni_sig!("(Landroid/content/Context;Z)I"),
                                &[context_arg, JValue::Bool(*enabled)],
                            )?
                            .i(),
                        PlaybackCommand::Stop => env
                            .call_static_method(
                                class,
                                jni_str!("stop"),
                                jni_sig!("(Landroid/content/Context;)I"),
                                &[context_arg],
                            )?
                            .i(),
                    }
                })
            })?;

            if code == OK {
                Ok(())
            } else {
                Err(PlaybackError {
                    message: match code {
                        ERROR_NOT_RUNNING => "Playback is not running".to_string(),
                        ERROR_INVALID_QUEUE => "Playback queue was rejected".to_string(),
                        _ => "Playback command could not be sent".to_string(),
                    },
                    retryable: false,
                })
            }
        }
    }

    fn with_host<R>(
        f: impl FnOnce(&mut Env<'_>, &Global<JClass<'static>>, &JObject<'_>) -> Result<R, PlaybackError>,
    ) -> Result<R, PlaybackError> {
        match frust_plugin::android::with_jni_env(|env, context| {
            let class = host_class(env, context)?;
            f(env, class, context)
        }) {
            Ok(inner) => inner,
            Err(err) => Err(PlaybackError {
                message: format!("Playback bridge unavailable: {err}"),
                retryable: false,
            }),
        }
    }

    fn host_class<'a>(
        env: &mut Env<'a>,
        context: &JObject<'_>,
    ) -> Result<&'static Global<JClass<'static>>, PlaybackError> {
        if let Some(class) = HOST_CLASS.get() {
            return Ok(class);
        }
        let class = run_jni(env, "loading PlaybackBridge", |env| {
            let loader = env
                .call_method(
                    context,
                    jni_str!("getClassLoader"),
                    jni_sig!("()Ljava/lang/ClassLoader;"),
                    &[],
                )?
                .l()?;
            let name = env.new_string(HOST_CLASS_BINARY)?;
            let class = env
                .call_method(
                    &loader,
                    jni_str!("loadClass"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                    &[JValue::Object(&name)],
                )?
                .l()?;
            let class = env.cast_local::<JClass>(class)?;
            env.new_global_ref(class)
        })?;
        Ok(HOST_CLASS.get_or_init(|| class))
    }

    fn run_jni<'local, T>(
        env: &mut Env<'local>,
        op: &str,
        f: impl FnOnce(&mut Env<'local>) -> Result<T, jni::errors::Error>,
    ) -> Result<T, PlaybackError> {
        let result = f(env);
        if env.exception_check() {
            env.exception_clear();
            log::warn!("playback bridge: Java exception during {op}");
            return Err(PlaybackError {
                message: "Playback bridge failed".to_string(),
                retryable: false,
            });
        }
        result.map_err(|err| {
            log::warn!("playback bridge: JNI error during {op}: {err}");
            PlaybackError {
                message: "Playback bridge failed".to_string(),
                retryable: false,
            }
        })
    }

    /// `PlaybackBridge.nativeOnState(snapshotJson: String)` — Kotlin reports a
    /// new authoritative snapshot from the Android main thread.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_ytmrs_ytm_1android_PlaybackBridge_nativeOnState<'local>(
        mut env: EnvUnowned<'local>,
        _class: JClass<'local>,
        snapshot_json: JString<'local>,
    ) {
        env.with_env(|env| {
            if snapshot_json.is_null() {
                return Ok(());
            }
            match snapshot_json.try_to_string(env) {
                Ok(json) => match PlaybackSnapshot::from_json(&json) {
                    Ok(snapshot) => update_from_service(snapshot),
                    Err(err) => log::warn!("playback snapshot rejected: {err}"),
                },
                Err(err) => log::warn!("playback snapshot string unreadable: {err}"),
            }
            Ok::<(), jni::errors::Error>(())
        })
        .resolve::<LogErrorAndDefault>();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use frust::GetUntracked;
    use ytm_core::{
        PlaybackCommand, PlaybackError, PlaybackItem, PlaybackSnapshot, PlaybackStatus,
    };

    use super::{PlaybackBackend, PlaybackSession, update_from_service};

    #[derive(Default)]
    struct FakeBackend {
        sent: Mutex<Vec<PlaybackCommand>>,
        fail: Mutex<Option<PlaybackError>>,
    }

    impl PlaybackBackend for FakeBackend {
        fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError> {
            self.sent.lock().unwrap().push(command);
            match self.fail.lock().unwrap().clone() {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }
    }

    fn snapshot_with_title(title: &str) -> PlaybackSnapshot {
        PlaybackSnapshot {
            status: PlaybackStatus::Playing,
            current: Some(PlaybackItem {
                id: "tone".to_string(),
                title: title.to_string(),
                artist: "test".to_string(),
                album: None,
                duration_ms: Some(12_000),
            }),
            ..PlaybackSnapshot::default()
        }
    }

    #[test]
    fn commands_are_forwarded_to_the_backend() {
        let backend = Arc::new(FakeBackend::default());
        let session = PlaybackSession::start_with(backend.clone(), PlaybackSnapshot::default());
        session.command(PlaybackCommand::Play);
        session.command(PlaybackCommand::Pause);
        session.command(PlaybackCommand::SeekTo(2_500));
        session.command(PlaybackCommand::Next);
        session.command(PlaybackCommand::Previous);
        session.command(PlaybackCommand::SetRepeat(ytm_core::RepeatMode::All));
        session.command(PlaybackCommand::SetShuffle(true));
        session.command(PlaybackCommand::Stop);
        assert_eq!(
            *backend.sent.lock().unwrap(),
            vec![
                PlaybackCommand::Play,
                PlaybackCommand::Pause,
                PlaybackCommand::SeekTo(2_500),
                PlaybackCommand::Next,
                PlaybackCommand::Previous,
                PlaybackCommand::SetRepeat(ytm_core::RepeatMode::All),
                PlaybackCommand::SetShuffle(true),
                PlaybackCommand::Stop,
            ]
        );
        assert_eq!(session.snapshot().status, PlaybackStatus::Idle);
    }

    #[test]
    fn service_snapshots_update_the_reactive_state() {
        let backend = Arc::new(FakeBackend::default());
        let session = PlaybackSession::start_with(backend, PlaybackSnapshot::default());
        let next = snapshot_with_title("Song A");
        update_from_service(next.clone());
        assert_eq!(session.snapshot(), next);
        assert_eq!(
            session.signal.get_untracked().status,
            PlaybackStatus::Playing
        );
    }

    #[test]
    fn backend_failure_is_reported_as_an_error_snapshot() {
        let backend = Arc::new(FakeBackend::default());
        *backend.fail.lock().unwrap() = Some(PlaybackError {
            message: "Playback is not running".to_string(),
            retryable: false,
        });
        let session = PlaybackSession::start_with(backend, PlaybackSnapshot::default());
        session.command(PlaybackCommand::Play);
        let snapshot = session.snapshot();
        assert_eq!(snapshot.status, PlaybackStatus::Error);
        assert_eq!(snapshot.error.unwrap().message, "Playback is not running");
    }
}
