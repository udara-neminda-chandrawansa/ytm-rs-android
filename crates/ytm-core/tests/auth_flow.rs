use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use ytm_core::{
    AccountInfo, Api, BoxFuture, CoreError, HttpResponse, HttpTransport, MemoryStore, Session,
    StateStore,
};

#[derive(Clone, Debug)]
struct RecordedRequest {
    url: String,
    headers: Vec<(String, String)>,
}

struct ScriptedTransport {
    responses: Mutex<VecDeque<Result<HttpResponse, CoreError>>>,
    requests: Mutex<Vec<RecordedRequest>>,
}

impl ScriptedTransport {
    fn new(responses: Vec<Result<HttpResponse, CoreError>>) -> Self {
        Self {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn take_requests(&self) -> Vec<RecordedRequest> {
        std::mem::take(&mut *self.requests.lock().unwrap())
    }
}

impl HttpTransport for ScriptedTransport {
    fn post_json(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        _body: Value,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        self.requests
            .lock()
            .unwrap()
            .push(RecordedRequest { url, headers });
        let next = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("scripted response");
        Box::pin(async move { next })
    }

    fn get_text(
        &self,
        url: String,
        headers: Vec<(String, String)>,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        self.requests
            .lock()
            .unwrap()
            .push(RecordedRequest { url, headers });
        let next = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("scripted response");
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

fn ok_response(body: impl Into<String>, set_cookie: Vec<&str>) -> Result<HttpResponse, CoreError> {
    Ok(HttpResponse {
        status: 200,
        body: body.into(),
        set_cookie: set_cookie.into_iter().map(str::to_owned).collect(),
        final_url: None,
    })
}

fn music_home_html() -> String {
    let padding = "x".repeat(120_000);
    format!(
        r#"<html>"INNERTUBE_CONTEXT_GL":"US","INNERTUBE_CLIENT_VERSION":"1.20261006.10.00","VISITOR_DATA":"anon_vis"{padding}</html>"#
    )
}

#[tokio::test]
async fn sign_in_persists_session_signs_requests_and_rotates_cookies() {
    let web_store = Arc::new(MemoryStore::new());
    let session_store = Arc::new(MemoryStore::new());
    let transport = Arc::new(ScriptedTransport::new(vec![
        // 1. session_from_cookie -> youtube.com/results
        ok_response(
            r#"{"USER_SESSION_ID":"uid_1","datasyncId":"brand42||uid_1","SESSION_INDEX":"2","VISITOR_DATA":"signed_vis"}"#,
            vec!["__Secure-1PSIDTS=rotated_1; Domain=.youtube.com; Path=/"],
        ),
        // 2. account_info -> web() fetches music.youtube.com/
        ok_response(music_home_html(), vec![]),
        // 3. account_info -> account/account_menu
        ok_response(
            json!({
                "actions": [{
                    "openPopupAction": {
                        "popup": {
                            "multiPageMenuRenderer": {
                                "header": {
                                    "activeAccountHeaderRenderer": {
                                        "accountName": { "runs": [{ "text": "Alice" }] },
                                        "accountPhoto": { "thumbnails": [{ "url": "https://example.com/a.jpg" }] }
                                    }
                                }
                            }
                        }
                    }
                }]
            })
            .to_string(),
            vec!["SIDCC=rotated_sidcc; Domain=.youtube.com; Path=/"],
        ),
    ]));

    let api =
        Api::with_transport_and_stores(transport.clone(), web_store.clone(), session_store.clone());
    assert!(!api.is_signed_in());

    let session = api
        .session_from_cookie("SAPISID=sapi_secret; SID=sid_secret")
        .await
        .unwrap();
    api.sign_in(session);
    assert!(api.is_signed_in());
    assert_eq!(api.epoch(), 1);

    let info = api.account_info().await.unwrap();
    assert_eq!(
        info,
        AccountInfo {
            name: Some("Alice".into()),
            photo_url: Some("https://example.com/a.jpg".into()),
        }
    );

    let reqs = transport.take_requests();
    let menu_req = reqs
        .iter()
        .find(|r| r.url.contains("account/account_menu"))
        .expect("account_menu request");
    assert!(
        menu_req
            .headers
            .iter()
            .any(|(k, v)| k == "Authorization" && v.starts_with("SAPISIDHASH "))
    );
    assert!(
        menu_req
            .headers
            .iter()
            .any(|(k, v)| k == "X-Goog-AuthUser" && v == "2")
    );
    assert!(
        menu_req
            .headers
            .iter()
            .any(|(k, v)| k == "X-Goog-PageId" && v == "brand42")
    );
    assert!(
        menu_req
            .headers
            .iter()
            .any(|(k, v)| k == "X-Goog-Visitor-Id" && v == "signed_vis")
    );

    // Reloading from the same session_store restores the rotated session.
    let reloaded = Api::with_transport_and_stores(
        Arc::new(ScriptedTransport::new(vec![])),
        web_store,
        session_store.clone(),
    );
    let restored = reloaded.account().expect("restored session");
    assert!(restored.cookie.contains("__Secure-1PSIDTS=rotated_1"));
    assert!(restored.cookie.contains("SIDCC=rotated_sidcc"));

    reloaded.sign_out();
    assert!(!reloaded.is_signed_in());
    assert!(session_store.load().unwrap_or_default().is_empty());
}

#[tokio::test]
async fn logged_out_response_and_401_flag_signed_out() {
    let web_store = Arc::new(MemoryStore::new());
    let session_store = Arc::new(MemoryStore::new());
    let transport = Arc::new(ScriptedTransport::new(vec![
        ok_response(music_home_html(), vec![]),
        ok_response(
            json!({
                "responseContext": {
                    "serviceTrackingParams": [{
                        "service": "GFEEDBACK",
                        "params": [{ "key": "logged_in", "value": "0" }]
                    }]
                }
            })
            .to_string(),
            vec![],
        ),
        Ok(HttpResponse {
            status: 401,
            body: String::new(),
            set_cookie: vec![],
            final_url: None,
        }),
    ]));

    let api = Api::with_transport_and_stores(transport, web_store, session_store);
    api.sign_in(Session::new("SAPISID=s1".into(), 0, None));

    let err = api.account_info().await.unwrap_err();
    assert_eq!(err, CoreError::Unauthorized);
    assert!(api.take_signed_out());
    assert!(!api.take_signed_out());

    let err = api.rotate_cookies().await.unwrap_err();
    assert_eq!(err, CoreError::Unauthorized);
    assert!(api.take_signed_out());
}
