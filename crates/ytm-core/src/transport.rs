//! Anonymous InnerTube transport extracted from upstream `ytm-rs/src/ytmapi.rs`.
//!
//! Adaptations for the Android/portable boundary:
//! - HTTP and persistent state are injected through [`HttpTransport`] and
//!   [`StateStore`] seams (tests use fakes/in-memory; the app supplies paths).
//! - Signed-in sessions, cookie rotation, account channels, proxy/Tor switching,
//!   retry journals, and desktop filesystem locations are intentionally omitted.
//! - Every failure is mapped to [`CoreError`] with user-safe text only.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::{
    AccountInfo, Session, logged_out, parse_account_info, parse_session_from_youtube_html,
};
use crate::error::CoreError;
use crate::locale::Locale;
use crate::store::{MemoryStore, StateStore};

const ORIGIN: &str = "https://music.youtube.com";
/// Used until the live version is read from music.youtube.com.
const FALLBACK_VERSION: &str = "1.20261006.10.00";
/// How long a scraped client version (and visitor ID) is trusted before re-reading it.
const REFRESH: Duration = Duration::from_secs(24 * 3600);
/// Accepts YouTube's cookie consent, so anonymous requests get content, not a consent page.
const CONSENT: &str = "SOCS=CAISAiAD";
/// Mobile web `WEB_REMIX` browser user agent from upstream `webmusic.rs`.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const REGION_MESSAGE: &str = "YouTube Music is not available in this region";

/// Boxed future returned by the HTTP seam.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Result of one HTTP exchange. Non-2xx statuses are returned as values so the
/// core owns status classification and retry policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub set_cookie: Vec<String>,
    /// Final URL after redirects, when the transport knows it (consent-host detection).
    pub final_url: Option<String>,
}

/// Injectable HTTP seam. Production uses [`ReqwestTransport`]; tests inject
/// deterministic fixture responses without touching the network.
pub trait HttpTransport: Send + Sync {
    /// POST a JSON body and return the response status/body/headers.
    fn post_json(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Value,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>>;

    /// GET a page and return the response status/body/headers.
    fn get_text(
        &self,
        url: String,
        headers: Vec<(String, String)>,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>>;

    /// Send a GET with a bounded `Range: bytes=start-end` header and return only
    /// the response status, without downloading the body. Used to detect stream
    /// servers that cut file URLs off past a byte offset.
    fn probe_range(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        start: u64,
        end: u64,
    ) -> BoxFuture<'_, Result<u16, CoreError>>;
}

/// Production HTTP transport using reqwest over rustls (ring provider) with
/// bundled Mozilla roots, matching Frust's network stack on Android.
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    pub fn new() -> Result<Self, CoreError> {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        // `ring::default_provider` is deprecated in rustls 0.23.48+ only because ring
        // lacks post-quantum key exchange. We still choose ring to match Frust's
        // network-image stack on Android (no aws-lc-rs/CMake build dependency).
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| CoreError::Network("could not configure TLS".into()))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        let client = reqwest::Client::builder()
            .use_preconfigured_tls(tls)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| CoreError::Network("could not initialize the HTTP client".into()))?;
        Ok(Self { client })
    }

    /// Build a transport around an app-owned client (its TLS/timeout settings apply).
    pub fn from_client(client: reqwest::Client) -> Self {
        Self { client }
    }
}

fn map_reqwest_error(e: &reqwest::Error) -> CoreError {
    if e.is_timeout() {
        CoreError::Timeout
    } else if e.is_connect() {
        CoreError::Network("could not connect to YouTube Music".into())
    } else {
        CoreError::Network("the request to YouTube Music failed".into())
    }
}

impl HttpTransport for ReqwestTransport {
    fn post_json(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Value,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        let client = self.client.clone();
        Box::pin(async move {
            let mut req = client.post(&url).timeout(Duration::from_secs(15));
            for (name, value) in headers {
                req = req.header(name.as_str(), value.as_str());
            }
            let resp = req
                .json(&body)
                .send()
                .await
                .map_err(|e| map_reqwest_error(&e))?;
            let status = resp.status().as_u16();
            let set_cookie = resp
                .headers()
                .get_all(reqwest::header::SET_COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok().map(str::to_owned))
                .collect();
            let final_url = Some(resp.url().to_string());
            let body = resp.text().await.map_err(|e| map_reqwest_error(&e))?;
            Ok(HttpResponse {
                status,
                body,
                set_cookie,
                final_url,
            })
        })
    }

    fn get_text(
        &self,
        url: String,
        headers: Vec<(String, String)>,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        let client = self.client.clone();
        Box::pin(async move {
            let mut req = client.get(&url).timeout(Duration::from_secs(20));
            for (name, value) in headers {
                req = req.header(name.as_str(), value.as_str());
            }
            let resp = req.send().await.map_err(|e| map_reqwest_error(&e))?;
            let status = resp.status().as_u16();
            let set_cookie = resp
                .headers()
                .get_all(reqwest::header::SET_COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok().map(str::to_owned))
                .collect();
            let final_url = Some(resp.url().to_string());
            let body = resp.text().await.map_err(|e| map_reqwest_error(&e))?;
            Ok(HttpResponse {
                status,
                body,
                set_cookie,
                final_url,
            })
        })
    }

    fn probe_range(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        start: u64,
        end: u64,
    ) -> BoxFuture<'_, Result<u16, CoreError>> {
        let client = self.client.clone();
        Box::pin(async move {
            let mut req = client
                .get(&url)
                .timeout(Duration::from_secs(8))
                .header(reqwest::header::RANGE, format!("bytes={start}-{end}"));
            for (name, value) in headers {
                req = req.header(name.as_str(), value.as_str());
            }
            let resp = req.send().await.map_err(|e| map_reqwest_error(&e))?;
            Ok(resp.status().as_u16())
        })
    }
}

/// Client version and visitor ID read from music.youtube.com, cached on the store.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct WebState {
    version: String,
    visitor_data: String,
    /// Unix seconds when read.
    at: u64,
}

/// One failed request attempt, with internal retry metadata.
#[derive(Debug, Clone)]
struct AttemptError {
    error: CoreError,
    retryable: bool,
    stale: bool,
}

impl AttemptError {
    fn new(error: CoreError, retryable: bool) -> Self {
        Self {
            error,
            retryable,
            stale: false,
        }
    }

    fn from_transport(error: CoreError) -> Self {
        // Upstream only retries anonymous timeouts, not every connect/network
        // failure: offline devices would otherwise wait through every backoff.
        let retryable = matches!(error, CoreError::Timeout);
        Self::new(error, retryable)
    }

    fn from_status(status: u16) -> Self {
        match status {
            400 => Self {
                error: CoreError::Parse("YouTube Music rejected the request".into()),
                retryable: true,
                stale: true,
            },
            401 => Self::new(CoreError::Unauthorized, false),
            403 | 429 => Self::new(CoreError::RateLimited, true),
            404 => Self::new(CoreError::NotFound, false),
            500..=599 => Self::new(
                CoreError::Unavailable(format!("YouTube Music answered HTTP {status}")),
                true,
            ),
            _ => Self::new(
                CoreError::Network(format!("YouTube Music answered HTTP {status}")),
                false,
            ),
        }
    }
}

/// Why reading music.youtube.com's page did not yield a usable web state.
enum PageFetchError {
    /// The short "not available in your area" stub.
    Region,
    Other(CoreError),
}

/// InnerTube API client used by the portable catalog and auth slices.
pub struct Api {
    transport: Arc<dyn HttpTransport>,
    store: Arc<dyn StateStore>,
    session_store: Arc<dyn StateStore>,
    web: tokio::sync::Mutex<Option<WebState>>,
    account: RwLock<Option<Arc<Session>>>,
    /// Changes on each sign-in or sign-out so in-flight requests can be told apart.
    epoch: AtomicU64,
    /// Set when a signed-in request returns 401 or `logged_in == "0"`.
    signed_out: AtomicBool,
    /// YouTube's Restricted Mode, asked for in every request.
    restricted: AtomicBool,
    /// Whether music.youtube.com reported this region as unsupported.
    region_unavailable: AtomicBool,
    /// When reading the page last failed (unix seconds), to back off retries.
    failed_at: AtomicU64,
    /// The language and country titles and names come in.
    locale: RwLock<Locale>,
}

impl Api {
    /// Build the production client around the reqwest/rustls transport.
    ///
    /// `store` holds only the public anonymous web-client cache (client version and
    /// visitor ID), never credentials.
    pub fn new(store: Arc<dyn StateStore>) -> Result<Self, CoreError> {
        Self::with_stores(store, Arc::new(MemoryStore::new()))
    }

    /// Build the production client with separate stores for the public web cache
    /// and the signed-in session.
    pub fn with_stores(
        store: Arc<dyn StateStore>,
        session_store: Arc<dyn StateStore>,
    ) -> Result<Self, CoreError> {
        let transport: Arc<dyn HttpTransport> = Arc::new(ReqwestTransport::new()?);
        Ok(Self::with_transport_and_stores(
            transport,
            store,
            session_store,
        ))
    }

    /// Build around injected HTTP and storage seams (fixture tests, custom hosts).
    pub fn with_transport(transport: Arc<dyn HttpTransport>, store: Arc<dyn StateStore>) -> Self {
        Self::with_transport_and_stores(transport, store, Arc::new(MemoryStore::new()))
    }

    /// Build around injected HTTP, web-cache, and session-storage seams.
    pub fn with_transport_and_stores(
        transport: Arc<dyn HttpTransport>,
        store: Arc<dyn StateStore>,
        session_store: Arc<dyn StateStore>,
    ) -> Self {
        let cached = store
            .load()
            .and_then(|bytes| serde_json::from_slice::<WebState>(&bytes).ok());
        let saved_session = session_store
            .load()
            .and_then(|bytes| serde_json::from_slice::<Session>(&bytes).ok())
            .filter(Session::has_auth_cookie)
            .map(Arc::new);
        Self {
            transport,
            store,
            session_store,
            web: tokio::sync::Mutex::new(cached),
            account: RwLock::new(saved_session),
            epoch: AtomicU64::new(0),
            signed_out: AtomicBool::new(false),
            restricted: AtomicBool::new(false),
            region_unavailable: AtomicBool::new(false),
            failed_at: AtomicU64::new(0),
            locale: RwLock::new(Locale::default()),
        }
    }

    /// Currently signed-in session, if any.
    pub fn account(&self) -> Option<Arc<Session>> {
        self.account
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn is_signed_in(&self) -> bool {
        self.account().is_some()
    }

    pub fn epoch(&self) -> u64 {
        self.epoch.load(Relaxed)
    }

    /// Save and activate a signed-in session.
    pub fn sign_in(&self, session: Session) {
        if let Ok(bytes) = serde_json::to_vec(&session) {
            self.session_store.save(&bytes);
        }
        *self
            .account
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(session));
        self.signed_out.store(false, Relaxed);
        self.epoch.fetch_add(1, Relaxed);
    }

    /// Clear the signed-in session from memory and the session store.
    pub fn sign_out(&self) {
        self.session_store.save(b"");
        *self
            .account
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.signed_out.store(false, Relaxed);
        self.epoch.fetch_add(1, Relaxed);
    }

    /// Returns `true` once if a signed-in request was rejected as signed out.
    pub fn take_signed_out(&self) -> bool {
        self.signed_out.swap(false, Relaxed)
    }

    fn keep_rotated_cookies(&self, used: &Session, set_cookies: &[String]) {
        if set_cookies.is_empty() {
            return;
        }
        let year = 1970 + unix_secs() / 31_556_952;
        let mut slot = self
            .account
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(current) = slot.as_ref() else {
            return;
        };
        if current.cookie != used.cookie {
            return;
        }
        if let Some(updated) = current.updated(set_cookies.iter().map(String::as_str), year) {
            if let Ok(bytes) = serde_json::to_vec(&updated) {
                self.session_store.save(&bytes);
            }
            *slot = Some(Arc::new(updated));
        }
    }

    /// Validate captured cookies against youtube.com and extract session metadata.
    pub async fn session_from_cookie(&self, cookie: &str) -> Result<Session, CoreError> {
        let headers = vec![
            ("User-Agent".into(), USER_AGENT.into()),
            ("Cookie".into(), cookie.to_owned()),
        ];
        let resp = self
            .transport
            .get_text(
                "https://www.youtube.com/results?search_query=".into(),
                headers,
            )
            .await?;
        if !(200..300).contains(&resp.status) {
            return Err(AttemptError::from_status(resp.status).error);
        }
        let year = 1970 + unix_secs() / 31_556_952;
        parse_session_from_youtube_html(cookie, &resp.body, &resp.set_cookie, year)
    }

    /// Ask Google for fresh session cookies, as an open YouTube tab does.
    pub async fn rotate_cookies(&self) -> Result<(), CoreError> {
        let Some(account) = self.account() else {
            return Ok(());
        };
        const ACCOUNTS: &str = "https://accounts.youtube.com";
        let headers = vec![
            ("User-Agent".into(), USER_AGENT.into()),
            ("Origin".into(), ACCOUNTS.into()),
            ("Content-Type".into(), "application/json".into()),
            ("Cookie".into(), account.cookie.clone()),
        ];
        let resp = self
            .transport
            .post_json(
                format!("{ACCOUNTS}/RotateCookies"),
                headers,
                json!([000, "-0000000000000000000"]),
            )
            .await?;
        if resp.status == 401 {
            self.signed_out.store(true, Relaxed);
            return Err(CoreError::Unauthorized);
        }
        if !(200..300).contains(&resp.status) {
            return Err(AttemptError::from_status(resp.status).error);
        }
        self.keep_rotated_cookies(&account, &resp.set_cookie);
        Ok(())
    }

    /// Fetch the signed-in account name and avatar URL via `account/account_menu`.
    pub async fn account_info(&self) -> Result<AccountInfo, CoreError> {
        let v = self
            .call_signed_in("account/account_menu", json!({}))
            .await?;
        parse_account_info(&v)
    }

    /// Restricted Mode: YouTube leaves out explicit songs and what else it finds mature.
    pub fn set_restricted(&self, on: bool) {
        self.restricted.store(on, Relaxed);
    }

    pub fn set_locale(&self, locale: Locale) {
        *self
            .locale
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = locale;
    }

    pub fn locale(&self) -> Locale {
        *self
            .locale
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// An anonymous visitor ID, fetched from music.youtube.com when missing or stale.
    pub async fn visitor_data(&self, fresh: bool) -> Result<String, CoreError> {
        let web = self.web(fresh).await?;
        if web.visitor_data.is_empty() {
            return Err(CoreError::Unavailable(
                "couldn't get a YouTube visitor ID".into(),
            ));
        }
        Ok(web.visitor_data)
    }

    /// The cached anonymous client version and visitor ID, read from music.youtube.com
    /// when missing, stale, or `fresh` (a refused request may be using stale values).
    ///
    /// Optional metadata refresh failures are surfaced as typed errors. If an older
    /// cached state exists, it is kept and used instead; otherwise a missing cache is
    /// reported rather than sending an anonymous request with no visitor ID.
    async fn web(&self, fresh: bool) -> Result<WebState, CoreError> {
        let mut slot = self.web.lock().await;
        let now = unix_secs();
        let stale = slot.as_ref().is_none_or(|w| {
            fresh || now.saturating_sub(w.at) > REFRESH.as_secs() || w.visitor_data.is_empty()
        });
        let backing_off = now.saturating_sub(self.failed_at.load(Relaxed)) < 30;
        if stale && !backing_off {
            match self.read_web().await {
                Ok(w) => {
                    if let Ok(bytes) = serde_json::to_vec(&w) {
                        self.store.save(&bytes);
                    }
                    *slot = Some(w);
                    self.region_unavailable.store(false, Relaxed);
                }
                Err(PageFetchError::Region) => {
                    self.region_unavailable.store(true, Relaxed);
                    self.failed_at.store(now, Relaxed);
                    return Err(CoreError::Unavailable(REGION_MESSAGE.into()));
                }
                Err(PageFetchError::Other(err)) => {
                    self.failed_at.store(now, Relaxed);
                    if let Some(cached) = slot.clone() {
                        return Ok(cached);
                    }
                    return Err(err);
                }
            }
        }
        Ok(slot.clone().unwrap_or_else(|| WebState {
            version: FALLBACK_VERSION.into(),
            visitor_data: String::new(),
            at: 0,
        }))
    }

    async fn read_web(&self) -> Result<WebState, PageFetchError> {
        let headers = vec![
            ("User-Agent".into(), USER_AGENT.into()),
            ("Cookie".into(), CONSENT.into()),
        ];
        let resp = self
            .transport
            .get_text(format!("{ORIGIN}/"), headers)
            .await
            .map_err(PageFetchError::Other)?;
        if !(200..300).contains(&resp.status) {
            return Err(PageFetchError::Other(
                AttemptError::from_status(resp.status).error,
            ));
        }
        let consent = resp
            .final_url
            .as_deref()
            .and_then(host_of)
            .is_some_and(|host| host.starts_with("consent."));
        if !resp.body.contains("\"INNERTUBE_CONTEXT_GL\"") && resp.body.len() < 100_000 {
            return Err(classify_short_page(&resp.body, consent));
        }
        let visitor_data = visitor_cookie(&resp.set_cookie)
            .or_else(|| between(&resp.body, "\"VISITOR_DATA\":\"", "\"").map(str::to_owned))
            .filter(|v| !v.is_empty())
            .ok_or(PageFetchError::Other(CoreError::Parse(
                "music.youtube.com page had no visitor data".into(),
            )))?;
        let version = between(&resp.body, "\"INNERTUBE_CLIENT_VERSION\":\"", "\"")
            .or_else(|| between(&resp.body, "\"INNERTUBE_CONTEXT_CLIENT_VERSION\":\"", "\""))
            .unwrap_or(FALLBACK_VERSION)
            .to_owned();
        Ok(WebState {
            version,
            visitor_data,
            at: unix_secs(),
        })
    }

    /// POST `body` to `/youtubei/v1/<endpoint>` anonymously, retrying transient refusals
    /// with the same backoff cadence as upstream.
    pub(crate) async fn call(&self, endpoint: &str, body: Value) -> Result<Value, CoreError> {
        self.call_with_auth(endpoint, body, false).await
    }

    /// POST `body` to `/youtubei/v1/<endpoint>` as the signed-in account.
    pub async fn call_signed_in(&self, endpoint: &str, body: Value) -> Result<Value, CoreError> {
        if self.account().is_none() {
            return Err(CoreError::Unauthorized);
        }
        self.call_with_auth(endpoint, body, true).await
    }

    /// POST `body` to `/youtubei/v1/<endpoint>`, optionally using the signed-in account.
    pub(crate) async fn call_with_auth(
        &self,
        endpoint: &str,
        body: Value,
        auth: bool,
    ) -> Result<Value, CoreError> {
        let account = if auth { self.account() } else { None };
        let mut attempt = self
            .call_once(endpoint, &body, account.as_deref(), false)
            .await;
        for (i, wait) in [500u64, 1_500, 3_000].into_iter().enumerate() {
            attempt = match attempt {
                Ok(v) => return Ok(v),
                Err(err) => {
                    if !err.retryable {
                        return Err(err.error);
                    }
                    let fresh = err.stale || i == 2;
                    tokio::time::sleep(Duration::from_millis(wait + unix_millis() % 300)).await;
                    let account = if auth { self.account() } else { None };
                    self.call_once(endpoint, &body, account.as_deref(), fresh)
                        .await
                }
            };
        }
        attempt.map_err(|e| e.error)
    }

    /// POST a JSON request to an absolute InnerTube URL outside the music host
    /// (the anonymous `/player` endpoint on www.youtube.com).
    pub(crate) async fn post_inner(
        &self,
        url: &str,
        headers: Vec<(String, String)>,
        body: Value,
    ) -> Result<Value, CoreError> {
        let resp = self
            .transport
            .post_json(url.to_owned(), headers, body)
            .await?;
        if !(200..300).contains(&resp.status) {
            return Err(AttemptError::from_status(resp.status).error);
        }
        serde_json::from_str(&resp.body)
            .map_err(|_| CoreError::Parse("YouTube returned an invalid response".into()))
    }

    /// GET text from an absolute media URL (an HLS master manifest).
    pub(crate) async fn get_text(
        &self,
        url: &str,
        headers: Vec<(String, String)>,
    ) -> Result<HttpResponse, CoreError> {
        self.transport.get_text(url.to_owned(), headers).await
    }

    /// Probe a bounded byte range on an absolute media URL and return its status.
    pub(crate) async fn probe_range(
        &self,
        url: &str,
        headers: Vec<(String, String)>,
        start: u64,
        end: u64,
    ) -> Result<u16, CoreError> {
        self.transport
            .probe_range(url.to_owned(), headers, start, end)
            .await
    }

    async fn call_once(
        &self,
        endpoint: &str,
        body: &Value,
        account: Option<&Session>,
        fresh: bool,
    ) -> Result<Value, AttemptError> {
        let mut web = self.web(fresh).await.map_err(|e| {
            // A metadata read that failed before the request is not retried here;
            // only an anonymous POST timeout/refusal gets the backoff loop.
            AttemptError::new(e, false)
        })?;
        if self.region_unavailable.load(Relaxed) {
            return Err(AttemptError::new(
                CoreError::Unavailable(REGION_MESSAGE.into()),
                false,
            ));
        }
        if let Some(visitor) = account.and_then(|a| a.visitor_data.as_ref()) {
            web.visitor_data = visitor.clone();
        }
        let mut payload = body.clone();
        let shared = self.locale();
        let named = |key: &str| body["context"]["client"][key].as_str().map(str::to_owned);
        let hl = named("hl").unwrap_or_else(|| shared.hl.to_owned());
        let gl = named("gl").unwrap_or_else(|| shared.gl.to_owned());
        payload["context"] = json!({
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": web.version,
                "platform": "DESKTOP",
                "originalUrl": ORIGIN,
                "visitorData": web.visitor_data,
                "hl": hl,
                "gl": gl,
                "timeZone": zone_name(),
                "utcOffsetMinutes": 0,
            },
            "request": {"useSsl": true},
            "user": {"lockedSafetyMode": false},
        });
        if self.restricted.load(Relaxed) {
            payload["context"]["user"]["enableSafetyMode"] = true.into();
        }
        let mut headers = vec![
            ("User-Agent".into(), USER_AGENT.into()),
            ("Origin".into(), ORIGIN.into()),
            ("X-Origin".into(), ORIGIN.into()),
            ("Referer".into(), ORIGIN.into()),
            ("X-YouTube-Client-Name".into(), "67".into()),
            ("X-YouTube-Client-Version".into(), web.version.clone()),
        ];
        if !web.visitor_data.is_empty() {
            headers.push(("X-Goog-Visitor-Id".into(), web.visitor_data.clone()));
        }
        match account {
            Some(session) => {
                let auth_headers = session
                    .sign_headers(ORIGIN, unix_secs())
                    .map_err(|e| AttemptError::new(e, false))?;
                headers.extend(auth_headers);
            }
            None => headers.push(("Cookie".into(), CONSENT.into())),
        }
        let url = format!("{ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false");
        let resp = self
            .transport
            .post_json(url, headers, payload)
            .await
            .map_err(AttemptError::from_transport)?;
        if let Some(session) = account {
            self.keep_rotated_cookies(session, &resp.set_cookie);
        }
        if !(200..300).contains(&resp.status) {
            if account.is_some() && resp.status == 401 {
                self.signed_out.store(true, Relaxed);
            }
            return Err(AttemptError::from_status(resp.status));
        }
        let value: Value = serde_json::from_str(&resp.body).map_err(|_| {
            AttemptError::new(
                CoreError::Parse("YouTube Music returned an invalid response".into()),
                false,
            )
        })?;
        if account.is_some() && logged_out(&value) {
            self.signed_out.store(true, Relaxed);
            return Err(AttemptError::new(CoreError::Unauthorized, false));
        }
        Ok(value)
    }
}

fn classify_short_page(html: &str, consent: bool) -> PageFetchError {
    let lower = html.to_ascii_lowercase();
    if ["google.com/sorry", "unusual traffic", "recaptcha"]
        .iter()
        .any(|m| lower.contains(m))
    {
        PageFetchError::Other(CoreError::RateLimited)
    } else if consent {
        PageFetchError::Other(CoreError::Unavailable(
            "music.youtube.com asked to accept its cookies first".into(),
        ))
    } else if html.trim().is_empty() {
        PageFetchError::Other(CoreError::Unavailable(
            "music.youtube.com sent an empty page".into(),
        ))
    } else {
        PageFetchError::Region
    }
}

fn visitor_cookie(set_cookie: &[String]) -> Option<String> {
    set_cookie.iter().find_map(|c| {
        let v = c.strip_prefix("__Secure-YEC=")?.split(';').next()?;
        (!v.is_empty()).then(|| v.to_owned())
    })
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split('/').next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    host.split(':').next()
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = s.find(start)? + start.len();
    let j = s[i..].find(end)?;
    Some(&s[i..i + j])
}

fn zone_name() -> String {
    // The core is platform-neutral; Android/iOS use UTC unless the app supplies a
    // locale/time-zone seam later. YouTube treats the zone as an optional hint.
    "UTC".into()
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_finds_ytcfg_values() {
        let html = r#"ytcfg.set({"INNERTUBE_CLIENT_VERSION":"1.20261006.10.00","VISITOR_DATA":"Cgt4eXo%3D"});"#;
        assert_eq!(
            between(html, "\"INNERTUBE_CLIENT_VERSION\":\"", "\""),
            Some("1.20261006.10.00")
        );
        assert_eq!(
            between(html, "\"VISITOR_DATA\":\"", "\""),
            Some("Cgt4eXo%3D")
        );
        assert_eq!(between(html, "\"MISSING\":\"", "\""), None);
    }

    #[test]
    fn short_pages_are_told_apart() {
        let kind = |html: &str, consent: bool| match classify_short_page(html, consent) {
            PageFetchError::Region => ("region", None),
            PageFetchError::Other(e) => ("other", Some(e)),
        };
        assert_eq!(
            kind(
                "<html><body>YouTube Music isn't available in your country</body></html>",
                false
            ),
            ("region", None)
        );
        assert_eq!(
            kind(
                r#"<form action="https://www.google.com/sorry/index" method="get">"#,
                false
            ),
            ("other", Some(CoreError::RateLimited))
        );
        assert_eq!(
            kind(
                "Our systems have detected Unusual Traffic from your computer network.",
                false
            ),
            ("other", Some(CoreError::RateLimited))
        );
        assert!(matches!(
            kind(r#"<div class="g-recaptcha"></div>"#, false),
            ("other", Some(CoreError::RateLimited))
        ));
        let consent_msg = "music.youtube.com asked to accept its cookies first";
        assert!(matches!(
            kind("<html><body>Before you continue to YouTube</body></html>", true),
            ("other", Some(CoreError::Unavailable(m))) if m == consent_msg
        ));
        assert!(matches!(
            kind(" \n", false),
            ("other", Some(CoreError::Unavailable(_)))
        ));
    }

    #[test]
    fn status_categories_are_typed_and_never_echo_response_bodies() {
        let classify = |status| {
            let e = AttemptError::from_status(status);
            (e.error, e.retryable, e.stale)
        };
        assert_eq!(
            classify(400),
            (
                CoreError::Parse("YouTube Music rejected the request".into()),
                true,
                true
            )
        );
        assert_eq!(classify(401), (CoreError::Unauthorized, false, false));
        assert_eq!(classify(403), (CoreError::RateLimited, true, false));
        assert_eq!(classify(404), (CoreError::NotFound, false, false));
        assert_eq!(classify(429), (CoreError::RateLimited, true, false));
        assert_eq!(
            classify(503),
            (
                CoreError::Unavailable("YouTube Music answered HTTP 503".into()),
                true,
                false
            )
        );
        assert_eq!(
            classify(418),
            (
                CoreError::Network("YouTube Music answered HTTP 418".into()),
                false,
                false
            )
        );
    }

    #[test]
    fn visitor_cookie_and_consent_host_are_read_without_echoing_secrets() {
        let cookies = vec![
            "__Secure-YEC=abc123; Path=/; Secure".into(),
            "OTHER=x".into(),
        ];
        assert_eq!(visitor_cookie(&cookies).as_deref(), Some("abc123"));
        assert_eq!(visitor_cookie(&[]), None);
        assert_eq!(
            host_of("https://consent.youtube.com/m?continue=1"),
            Some("consent.youtube.com")
        );
        assert_eq!(
            host_of("https://music.youtube.com:443/"),
            Some("music.youtube.com")
        );
        assert_eq!(host_of("not a url"), None);
    }
}
