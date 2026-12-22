//! UI-side YouTube Music authentication session and Android WebView/Keystore bridge.
//!
//! On Android, Google sign-in runs in [`SignInActivity`] (system WebView) and
//! hands the captured `music.youtube.com` cookies to Rust over JNI. The
//! session is persisted in Android Keystore via [`SignInBridge`] and never
//! logged.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use frust::{AsyncValue, Get, GetUntracked, RwSignal, Set, UseTask, use_task};
use ytm_core::{AccountInfo, CoreError};

use crate::api::ApiProvider;

/// User-facing account summary shown in Settings once signed in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountSummary {
    pub name: Option<String>,
    pub photo_url: Option<String>,
}

impl From<AccountInfo> for AccountSummary {
    fn from(info: AccountInfo) -> Self {
        Self {
            name: info.name,
            photo_url: info.photo_url,
        }
    }
}

/// Explicit sign-in state rendered by Settings -> Account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AuthStatus {
    #[default]
    SignedOut,
    SigningIn,
    SignedIn(AccountSummary),
    Error(String),
}

/// Platform adapter that launches the Google sign-in flow and clears WebView cookies.
pub trait SignInBackend: Send + Sync {
    fn start_sign_in(&self) -> Result<(), String>;
    fn clear_web_cookies(&self);
}

#[derive(Clone)]
enum AuthRequest {
    Idle,
    Restore,
    ExchangeCookie(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AuthTaskResult {
    Idle,
    SignedIn(AccountSummary),
    SignedOut,
    Error(String),
}

/// Callback target for the active [`AuthSession`] on the UI thread.
#[derive(Clone)]
struct AuthCallbacks {
    status: RwSignal<AuthStatus>,
    request: Rc<RefCell<AuthRequest>>,
    task: UseTask<AuthTaskResult>,
}

thread_local! {
    static UI_AUTH: RefCell<Option<AuthCallbacks>> = const { RefCell::new(None) };
}

/// Deliver a captured cookie header from the platform WebView on the UI thread.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn deliver_cookie(cookie: String) {
    UI_AUTH.with(|slot| {
        if let Some(cb) = slot.borrow().as_ref() {
            cb.status.set(AuthStatus::SigningIn);
            *cb.request.borrow_mut() = AuthRequest::ExchangeCookie(cookie);
            cb.task.restart();
        }
    });
}

/// Deliver a user cancellation from the platform WebView on the UI thread.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn deliver_cancelled() {
    UI_AUTH.with(|slot| {
        if let Some(cb) = slot.borrow().as_ref()
            && matches!(cb.status.get_untracked(), AuthStatus::SigningIn)
        {
            cb.status.set(AuthStatus::SignedOut);
        }
    });
}

/// Deliver a platform WebView launch/load failure on the UI thread.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn deliver_failed(message: String) {
    UI_AUTH.with(|slot| {
        if let Some(cb) = slot.borrow().as_ref() {
            cb.status.set(AuthStatus::Error(message));
        }
    });
}

/// Owns the UI-facing auth status signal, platform sign-in backend, and async
/// cookie-validation task.
pub struct AuthSession {
    api: ApiProvider,
    backend: Arc<dyn SignInBackend>,
    status: RwSignal<AuthStatus>,
    request: Rc<RefCell<AuthRequest>>,
    task: UseTask<AuthTaskResult>,
    last_handled: CellOrOption,
}

type CellOrOption = Rc<RefCell<Option<AuthTaskResult>>>;

impl AuthSession {
    pub(crate) fn start(api: ApiProvider) -> Self {
        Self::start_with(api, default_backend())
    }

    pub(crate) fn start_with(api: ApiProvider, backend: Arc<dyn SignInBackend>) -> Self {
        let initial_signed_in = api.get().is_ok_and(|a| a.is_signed_in());
        let initial_status = if initial_signed_in {
            AuthStatus::SignedIn(AccountSummary::default())
        } else {
            AuthStatus::SignedOut
        };
        let status = RwSignal::new(initial_status);
        let initial_req = if initial_signed_in {
            AuthRequest::Restore
        } else {
            AuthRequest::Idle
        };
        let request = Rc::new(RefCell::new(initial_req));
        let req_cell = Rc::clone(&request);
        let api_for_task = api.clone();
        let task = use_task(move || {
            let req = req_cell.borrow().clone();
            let api = api_for_task.clone();
            async move { Ok::<AuthTaskResult, CoreError>(execute_auth_request(api, req).await) }
        });

        let callbacks = AuthCallbacks {
            status,
            request: Rc::clone(&request),
            task: task.clone(),
        };
        UI_AUTH.with(|slot| *slot.borrow_mut() = Some(callbacks));

        Self {
            api,
            backend,
            status,
            request,
            task,
            last_handled: Rc::new(RefCell::new(None)),
        }
    }

    /// Current auth status, read reactively from `build`.
    pub fn status(&self) -> AuthStatus {
        self.status.get()
    }

    /// Synchronize async task completions and revoked-session flags into `status`.
    pub fn sync(&self) {
        if let Ok(client) = self.api.get()
            && client.take_signed_out()
        {
            client.sign_out();
            self.backend.clear_web_cookies();
            self.status.set(AuthStatus::Error(
                "Session expired; please sign in again".into(),
            ));
            return;
        }

        if let AsyncValue::Ready(result) = self.task.signal().get() {
            let already_handled = self.last_handled.borrow().as_ref() == Some(&result);
            if !already_handled {
                *self.last_handled.borrow_mut() = Some(result.clone());
                match result {
                    AuthTaskResult::Idle => {}
                    AuthTaskResult::SignedIn(summary) => {
                        self.status.set(AuthStatus::SignedIn(summary));
                    }
                    AuthTaskResult::SignedOut => {
                        self.status.set(AuthStatus::SignedOut);
                    }
                    AuthTaskResult::Error(msg) => {
                        self.status.set(AuthStatus::Error(msg));
                    }
                }
            }
        }
    }

    /// Launch the Google sign-in flow.
    pub fn start_sign_in(&self) {
        self.status.set(AuthStatus::SigningIn);
        if let Err(err) = self.backend.start_sign_in() {
            self.status.set(AuthStatus::Error(err));
        }
    }

    /// Cancel an in-progress sign-in UI state.
    pub fn cancel_sign_in(&self) {
        if matches!(self.status.get_untracked(), AuthStatus::SigningIn) {
            self.status.set(AuthStatus::SignedOut);
        }
    }

    /// Sign out, clear persisted session, and clear WebView cookies.
    pub fn sign_out(&self) {
        if let Ok(client) = self.api.get() {
            client.sign_out();
        }
        self.backend.clear_web_cookies();
        if let Some(loader) = frust_network_image::NetworkImages::loader() {
            loader.clear_all();
        }
        *self.request.borrow_mut() = AuthRequest::Idle;
        self.status.set(AuthStatus::SignedOut);
    }
}

impl Drop for AuthSession {
    fn drop(&mut self) {
        let status = self.status;
        let _ = UI_AUTH.try_with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.as_ref().is_some_and(|cb| cb.status == status) {
                *slot = None;
            }
        });
    }
}

async fn execute_auth_request(api_provider: ApiProvider, request: AuthRequest) -> AuthTaskResult {
    match request {
        AuthRequest::Idle => AuthTaskResult::Idle,
        AuthRequest::Restore => {
            let Ok(api) = api_provider.get() else {
                return AuthTaskResult::Idle;
            };
            if !api.is_signed_in() {
                return AuthTaskResult::SignedOut;
            }
            if let Err(CoreError::Unauthorized) = api.rotate_cookies().await {
                api.sign_out();
                return AuthTaskResult::Error("Session expired; please sign in again".into());
            }
            match api.account_info().await {
                Ok(info) => AuthTaskResult::SignedIn(info.into()),
                Err(CoreError::Unauthorized) => {
                    api.sign_out();
                    AuthTaskResult::Error("Session expired; please sign in again".into())
                }
                Err(_) => {
                    // Offline or transient error on startup: keep the persisted session.
                    AuthTaskResult::SignedIn(AccountSummary::default())
                }
            }
        }
        AuthRequest::ExchangeCookie(cookie) => {
            let api = match api_provider.get() {
                Ok(api) => api,
                Err(err) => return AuthTaskResult::Error(err.to_string()),
            };
            let session = match api.session_from_cookie(&cookie).await {
                Ok(session) => session,
                Err(err) => return AuthTaskResult::Error(err.to_string()),
            };
            api.sign_in(session);
            let summary = match api.account_info().await {
                Ok(info) => info.into(),
                Err(_) => AccountSummary::default(),
            };
            AuthTaskResult::SignedIn(summary)
        }
    }
}

fn default_backend() -> Arc<dyn SignInBackend> {
    #[cfg(target_os = "android")]
    {
        Arc::new(android::AndroidSignInBackend)
    }
    #[cfg(not(target_os = "android"))]
    {
        Arc::new(UnavailableSignInBackend)
    }
}

#[cfg(not(target_os = "android"))]
struct UnavailableSignInBackend;

#[cfg(not(target_os = "android"))]
impl SignInBackend for UnavailableSignInBackend {
    fn start_sign_in(&self) -> Result<(), String> {
        Err("Google sign-in is only available on Android".to_string())
    }

    fn clear_web_cookies(&self) {}
}

#[cfg(target_os = "android")]
pub(crate) mod android {
    use std::sync::OnceLock;

    use jni::Env;
    use jni::errors::LogErrorAndDefault;
    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::refs::Global;
    use jni::{EnvUnowned, jni_sig, jni_str};
    use ytm_core::StateStore;

    use super::{SignInBackend, deliver_cancelled, deliver_cookie, deliver_failed};

    const HOST_CLASS_BINARY: &str = "dev.ytmrs.ytm_android.SignInBridge";
    const OK: i32 = 0;
    const KIND_COOKIE: i32 = 0;
    const KIND_CANCELLED: i32 = 1;
    const KIND_FAILED: i32 = 2;

    static HOST_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

    pub(super) struct AndroidSignInBackend;

    impl SignInBackend for AndroidSignInBackend {
        fn start_sign_in(&self) -> Result<(), String> {
            let code = with_host(|env, class, context| {
                run_jni(env, "SignInBridge.startSignIn", |env| {
                    env.call_static_method(
                        class,
                        jni_str!("startSignIn"),
                        jni_sig!("(Landroid/content/Context;)I"),
                        &[JValue::Object(context)],
                    )?
                    .i()
                })
            })?;
            if code == OK {
                Ok(())
            } else {
                Err("Could not open Google sign-in".to_string())
            }
        }

        fn clear_web_cookies(&self) {
            let _ = with_host(|env, class, context| {
                run_jni(env, "SignInBridge.clearWebCookies", |env| {
                    env.call_static_method(
                        class,
                        jni_str!("clearWebCookies"),
                        jni_sig!("(Landroid/content/Context;)V"),
                        &[JValue::Object(context)],
                    )?;
                    Ok(())
                })
            });
        }
    }

    /// Keystore-backed [`StateStore`] for the signed-in session JSON.
    pub(crate) struct AndroidSessionStore;

    impl StateStore for AndroidSessionStore {
        fn load(&self) -> Option<Vec<u8>> {
            with_host(|env, class, context| {
                run_jni(env, "SignInBridge.loadSession", |env| {
                    let obj = env
                        .call_static_method(
                            class,
                            jni_str!("loadSession"),
                            jni_sig!("(Landroid/content/Context;)Ljava/lang/String;"),
                            &[JValue::Object(context)],
                        )?
                        .l()?;
                    if obj.is_null() {
                        return Ok(None);
                    }
                    let jstr = env.cast_local::<JString>(obj)?;
                    let text = jstr.mutf8_chars(env)?.to_str().into_owned();
                    Ok(Some(text.into_bytes()))
                })
            })
            .ok()
            .flatten()
        }

        fn save(&self, data: &[u8]) {
            let text = match std::str::from_utf8(data) {
                Ok(s) => s,
                Err(_) => return,
            };
            let _ = with_host(|env, class, context| {
                run_jni(env, "SignInBridge.saveSession", |env| {
                    let payload = env.new_string(text)?;
                    let _ = env
                        .call_static_method(
                            class,
                            jni_str!("saveSession"),
                            jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Z"),
                            &[JValue::Object(context), JValue::Object(&payload)],
                        )?
                        .z()?;
                    Ok(())
                })
            });
        }
    }

    fn with_host<R>(
        f: impl FnOnce(&mut Env<'_>, &Global<JClass<'static>>, &JObject<'_>) -> Result<R, String>,
    ) -> Result<R, String> {
        match frust_plugin::android::with_jni_env(|env, context| {
            let class = host_class(env, context)?;
            f(env, class, context)
        }) {
            Ok(inner) => inner,
            Err(err) => Err(format!("Sign-in bridge unavailable: {err}")),
        }
    }

    fn host_class<'a>(
        env: &mut Env<'a>,
        context: &JObject<'_>,
    ) -> Result<&'static Global<JClass<'static>>, String> {
        if let Some(class) = HOST_CLASS.get() {
            return Ok(class);
        }
        let class = run_jni(env, "loading SignInBridge", |env| {
            let loader = env
                .call_method(
                    context,
                    jni_str!("getClassLoader"),
                    jni_sig!("()Ljava/lang/ClassLoader;"),
                    &[],
                )?
                .l()?;
            let name = env.new_string(HOST_CLASS_BINARY)?;
            let loaded = env
                .call_method(
                    &loader,
                    jni_str!("loadClass"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                    &[JValue::Object(&name)],
                )?
                .l()?;
            let jclass = env.cast_local::<JClass>(loaded)?;
            env.new_global_ref(jclass)
        })?;
        let _ = HOST_CLASS.set(class);
        Ok(HOST_CLASS.get().expect("SignInBridge class cached"))
    }

    fn run_jni<'a, T>(
        env: &mut Env<'a>,
        op: &str,
        f: impl FnOnce(&mut Env<'a>) -> jni::errors::Result<T>,
    ) -> Result<T, String> {
        f(env).map_err(|err| {
            env.exception_clear();
            log::warn!("SignInBridge JNI {op} failed: {err}");
            format!("Sign-in bridge failed during {op}")
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_ytmrs_ytm_1android_SignInBridge_nativeOnSignInResult(
        mut env: EnvUnowned<'_>,
        _class: JClass<'_>,
        kind: jni::sys::jint,
        payload: JString<'_>,
    ) {
        env.with_env(|env| -> jni::errors::Result<()> {
            let text = if payload.is_null() {
                String::new()
            } else {
                payload.mutf8_chars(env)?.to_str().into_owned()
            };
            match kind {
                KIND_COOKIE => deliver_cookie(text),
                KIND_CANCELLED => deliver_cancelled(),
                KIND_FAILED => deliver_failed(if text.is_empty() {
                    "Google sign-in failed".to_string()
                } else {
                    text
                }),
                _ => deliver_failed("Unexpected sign-in result".to_string()),
            }
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use frust::kurbo::Size;
    use frust::testing::{Tester, TesterOptions, find};
    use frust::{AnyView, any};
    use serde_json::{Value, json};
    use ytm_core::{
        Api, BoxFuture, CoreError, HttpResponse, HttpTransport, MemoryStore, PlaybackCommand,
        PlaybackError, PlaybackSnapshot,
    };

    use super::{AuthSession, SignInBackend, deliver_cancelled, deliver_cookie};
    use crate::api::ApiProvider;
    use crate::playback::{PlaybackBackend, PlaybackResolver, PlaybackSession};
    use crate::player::Player;
    use crate::queue::QueueSession;
    use crate::search::SearchSession;
    use crate::state::{AppState, Page};

    const PHONE: Size = Size::new(412.0, 915.0);

    struct NoopPlayback;
    impl PlaybackBackend for NoopPlayback {
        fn send(&self, _command: PlaybackCommand) -> Result<(), PlaybackError> {
            Ok(())
        }
    }

    struct FakeSignInBackend {
        started: AtomicBool,
        cookies_cleared: AtomicBool,
    }

    impl FakeSignInBackend {
        fn new() -> Self {
            Self {
                started: AtomicBool::new(false),
                cookies_cleared: AtomicBool::new(false),
            }
        }
    }

    impl SignInBackend for FakeSignInBackend {
        fn start_sign_in(&self) -> Result<(), String> {
            self.started.store(true, Ordering::Relaxed);
            Ok(())
        }

        fn clear_web_cookies(&self) {
            self.cookies_cleared.store(true, Ordering::Relaxed);
        }
    }

    struct ScriptedTransport {
        responses: Mutex<VecDeque<Result<HttpResponse, CoreError>>>,
    }

    impl ScriptedTransport {
        fn new(responses: Vec<Result<HttpResponse, CoreError>>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
            }
        }
    }

    impl HttpTransport for ScriptedTransport {
        fn post_json(
            &self,
            _url: String,
            _headers: Vec<(String, String)>,
            _body: Value,
        ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
            let next = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("scripted post response");
            Box::pin(async move { next })
        }

        fn get_text(
            &self,
            _url: String,
            _headers: Vec<(String, String)>,
        ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
            let next = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("scripted get response");
            Box::pin(async move { next })
        }

        fn probe_range(
            &self,
            _url: String,
            _headers: Vec<(String, String)>,
            _start: u64,
            _end: u64,
        ) -> BoxFuture<'_, Result<u16, CoreError>> {
            Box::pin(async { Ok(206) })
        }
    }

    fn music_home_html() -> String {
        let padding = "x".repeat(120_000);
        format!(
            r#"<html>"INNERTUBE_CONTEXT_GL":"US","INNERTUBE_CLIENT_VERSION":"1.20261006.10.00","VISITOR_DATA":"anon_vis"{padding}</html>"#
        )
    }

    #[test]
    fn settings_sign_in_and_sign_out_flow_updates_ui_and_session_store() {
        frust_material::install();
        let web_store = Arc::new(MemoryStore::new());
        let session_store = Arc::new(MemoryStore::new());
        let transport = Arc::new(ScriptedTransport::new(vec![
            Ok(HttpResponse {
                status: 200,
                body: r#"{"USER_SESSION_ID":"u1","SESSION_INDEX":"0","VISITOR_DATA":"vis_1"}"#
                    .into(),
                set_cookie: vec![],
                final_url: None,
            }),
            Ok(HttpResponse {
                status: 200,
                body: music_home_html(),
                set_cookie: vec![],
                final_url: None,
            }),
            Ok(HttpResponse {
                status: 200,
                body: json!({
                    "actions": [{
                        "openPopupAction": {
                            "popup": {
                                "multiPageMenuRenderer": {
                                    "header": {
                                        "activeAccountHeaderRenderer": {
                                            "accountName": { "runs": [{ "text": "Neminda" }] }
                                        }
                                    }
                                }
                            }
                        }
                    }]
                })
                .to_string(),
                set_cookie: vec![],
                final_url: None,
            }),
        ]));

        let api = ApiProvider::with_factory(Arc::new(move || {
            Ok(Api::with_transport_and_stores(
                transport.clone(),
                web_store.clone(),
                session_store.clone(),
            ))
        }));
        let backend = Arc::new(FakeSignInBackend::new());
        let api_for_setup = api.clone();
        let backend_for_setup = backend.clone();

        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let playback =
                PlaybackSession::start_with(Arc::new(NoopPlayback), PlaybackSnapshot::default());
            let resolver =
                PlaybackResolver::start(api_for_setup.clone(), playback.command_sender());
            let search = SearchSession::start_with_provider(api_for_setup.clone());
            let auth = AuthSession::start_with(api_for_setup.clone(), backend_for_setup.clone());
            let queue = QueueSession::start(api_for_setup.clone(), playback.command_sender());
            let mut state = AppState::with_sessions(
                search,
                Player::new(playback),
                queue,
                resolver,
                auth,
                None,
                None,
                None,
                None,
            );
            state.open(Page::Settings);
            (state, |state: &mut AppState| -> AnyView<AppState> {
                state.player.sync();
                if let Some(auth) = state.auth.as_ref() {
                    auth.sync();
                }
                if let Some(home) = state.home.as_ref() {
                    home.sync();
                }
                any(crate::ui::root(state))
            })
        });

        tester.pump(Duration::from_millis(20));
        assert!(!tester.find(&find::text("Sign in with Google")).is_empty());

        tester.tap(find::text("Sign in with Google"));
        tester.pump(Duration::from_millis(20));
        assert!(backend.started.load(Ordering::Relaxed));
        assert!(!tester.find(&find::text("Cancel sign-in")).is_empty());

        // Cancel returns to SignedOut.
        deliver_cancelled();
        tester.pump(Duration::from_millis(20));
        assert!(!tester.find(&find::text("Sign in with Google")).is_empty());

        // Start again and deliver valid cookies.
        tester.tap(find::text("Sign in with Google"));
        tester.pump(Duration::from_millis(20));
        deliver_cookie("SAPISID=sapi_test; SID=sid_test".into());
        tester.pump_until("signed-in account name", Duration::from_secs(5), |t| {
            !t.find(&find::text("Neminda")).is_empty()
        });

        assert!(!tester.find(&find::text("Signed in")).is_empty());
        assert!(api.get().unwrap().is_signed_in());

        // Sign out clears session and cookies.
        tester.tap(find::text("Sign out"));
        tester.pump(Duration::from_millis(20));
        assert!(backend.cookies_cleared.load(Ordering::Relaxed));
        assert!(!api.get().unwrap().is_signed_in());
        assert!(!tester.find(&find::text("Sign in with Google")).is_empty());
    }
}
