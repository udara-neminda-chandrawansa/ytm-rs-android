//! Google / YouTube Music session handling extracted from upstream
//! `ytm-rs/src/webmusic.rs` and `ytm-rs/src/ytmapi.rs`.
//!
//! Sensitive cookie values are never formatted in `Debug` output, logs, or
//! [`CoreError`] messages.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::CoreError;
use crate::search::{arr, text};

/// Signed-in Google cookies for `youtube.com` / `music.youtube.com` plus the
/// active account slot and optional brand-channel page ID.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Session {
    pub cookie: String,
    pub session_index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visitor_data: Option<String>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("cookie", &"<redacted>")
            .field("session_index", &self.session_index)
            .field("page_id", &self.page_id.as_deref().map(|_| "<present>"))
            .field(
                "visitor_data",
                &self.visitor_data.as_deref().map(|_| "<present>"),
            )
            .finish()
    }
}

/// Basic account profile returned by `account/account_menu`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    pub name: Option<String>,
    pub photo_url: Option<String>,
}

impl Session {
    pub fn new(cookie: String, session_index: u32, page_id: Option<String>) -> Self {
        Self {
            cookie,
            session_index,
            page_id,
            visitor_data: None,
        }
    }

    /// Look up one cookie value by exact name from the `Cookie` header string.
    fn get(&self, name: &str) -> Option<&str> {
        self.cookie
            .split(';')
            .find_map(|kv| kv.trim().strip_prefix(name)?.strip_prefix('='))
    }

    /// Whether the cookie header carries a first-party `SAPISID` cookie needed
    /// by `music.youtube.com`.
    pub fn has_auth_cookie(&self) -> bool {
        ["SAPISID", "__Secure-1PAPISID"]
            .iter()
            .any(|name| self.get(name).is_some_and(|v| !v.trim().is_empty()))
    }

    /// `SAPISIDHASH` authorization header value for `origin` at `unix_secs`.
    pub fn authorization(&self, origin: &str, unix_secs: u64) -> Result<String, CoreError> {
        let parts: Vec<String> = [
            ("SAPISIDHASH", "SAPISID"),
            ("SAPISID1PHASH", "__Secure-1PAPISID"),
            ("SAPISID3PHASH", "__Secure-3PAPISID"),
        ]
        .iter()
        .filter_map(|(scheme, cookie_name)| {
            let sid = self.get(cookie_name)?.trim();
            if sid.is_empty() {
                return None;
            }
            let digest = sha1_hex(format!("{unix_secs} {sid} {origin}").as_bytes());
            Some(format!("{scheme} {unix_secs}_{digest}"))
        })
        .collect();

        if parts.is_empty() {
            return Err(CoreError::Unauthorized);
        }
        Ok(parts.join(" "))
    }

    /// Build the signed-in HTTP headers for a request to `origin`.
    pub fn sign_headers(
        &self,
        origin: &str,
        unix_secs: u64,
    ) -> Result<Vec<(String, String)>, CoreError> {
        let mut headers = vec![
            ("Cookie".to_string(), self.cookie.clone()),
            (
                "Authorization".to_string(),
                self.authorization(origin, unix_secs)?,
            ),
            (
                "X-Goog-AuthUser".to_string(),
                self.session_index.to_string(),
            ),
        ];
        if let Some(page_id) = &self.page_id {
            headers.push(("X-Goog-PageId".to_string(), page_id.clone()));
        }
        Ok(headers)
    }

    /// Apply `Set-Cookie` headers from a YouTube response, keeping only
    /// `youtube.com`-wide, non-expired, non-deleted cookies. Returns `Some` if
    /// any cookie value changed or was added.
    pub fn updated<'a>(
        &self,
        set_cookies: impl IntoIterator<Item = &'a str>,
        current_year: u64,
    ) -> Option<Self> {
        let mut jar: Vec<(String, String)> = self
            .cookie
            .split(';')
            .filter_map(|kv| {
                let (k, v) = kv.trim().split_once('=')?;
                Some((k.to_owned(), v.to_owned()))
            })
            .collect();
        let mut changed = false;

        for line in set_cookies {
            let mut parts = line.split(';');
            let Some((name, value)) = parts.next().and_then(|kv| kv.trim().split_once('=')) else {
                continue;
            };
            let name = name.trim();
            let attrs: Vec<&str> = parts.collect();
            let attr = |key: &str| -> Option<&str> {
                attrs.iter().find_map(|a| {
                    a.trim()
                        .split_once('=')
                        .filter(|(k, _)| k.trim().eq_ignore_ascii_case(key))
                        .map(|(_, v)| v.trim())
                })
            };

            let wide = attr("domain").is_some_and(|d| {
                d.trim_start_matches('.')
                    .eq_ignore_ascii_case("youtube.com")
            });
            let gone = value.trim().is_empty()
                || attr("max-age").is_some_and(|a| a.parse::<i64>().is_ok_and(|a| a <= 0))
                || attr("expires")
                    .and_then(|e| {
                        e.split(|c: char| !c.is_ascii_digit())
                            .find(|t| t.len() == 4)?
                            .parse::<u64>()
                            .ok()
                    })
                    .is_some_and(|y| y < current_year);

            if !wide || gone {
                continue;
            }

            match jar.iter_mut().find(|(k, _)| k == name) {
                Some((_, v)) if v == value => {}
                Some((_, v)) => {
                    *v = value.to_owned();
                    changed = true;
                }
                None => {
                    jar.push((name.to_owned(), value.to_owned()));
                    changed = true;
                }
            }
        }

        changed.then(|| Self {
            cookie: jar
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; "),
            ..self.clone()
        })
    }
}

/// Extract a signed-in [`Session`] from `https://www.youtube.com/results?search_query=`
/// HTML and response `Set-Cookie` headers.
pub fn parse_session_from_youtube_html(
    cookie: &str,
    html: &str,
    set_cookies: &[String],
    current_year: u64,
) -> Result<Session, CoreError> {
    if !html.contains("\"USER_SESSION_ID\":\"") {
        return Err(CoreError::Unauthorized);
    }

    let page_id = between(html, "\"datasyncId\":\"", "\"").and_then(|d| {
        let (page, user) = d.split_once("||")?;
        (!user.is_empty()).then(|| page.to_owned())
    });
    let session_index = between(html, "\"SESSION_INDEX\":\"", "\"")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut session = Session::new(cookie.to_owned(), session_index, page_id);
    if let Some(updated) = session.updated(set_cookies.iter().map(String::as_str), current_year) {
        session = updated;
    }

    if !session.has_auth_cookie() {
        return Err(CoreError::Unauthorized);
    }

    session.visitor_data = between(html, "\"VISITOR_DATA\":\"", "\"")
        .filter(|v| !v.is_empty())
        .map(str::to_owned);

    Ok(session)
}

/// Parse `account/account_menu` response into [`AccountInfo`].
pub fn parse_account_info(v: &Value) -> Result<AccountInfo, CoreError> {
    let header = find_key(v, "activeAccountHeaderRenderer")
        .ok_or_else(|| CoreError::Parse("missing account header".into()))?;
    let name = text(&header["accountName"]);
    let photo_url = arr(&header["accountPhoto"]["thumbnails"])
        .last()
        .and_then(|t| t["url"].as_str())
        .map(str::to_owned);
    Ok(AccountInfo { name, photo_url })
}

/// Whether YouTube answered a signed-in request as signed out.
pub fn logged_out(v: &Value) -> bool {
    v["responseContext"]["serviceTrackingParams"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["params"].as_array().into_iter().flatten())
        .any(|p| p["key"] == "logged_in" && p["value"] == "0")
}

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => {
            if let Some(found) = map.get(key) {
                return Some(found);
            }
            map.values().find_map(|child| find_key(child, key))
        }
        Value::Array(items) => items.iter().find_map(|child| find_key(child, key)),
        _ => None,
    }
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = s.find(start)? + start.len();
    let j = s[i..].find(end)?;
    Some(&s[i..i + j])
}

/// Pure-Rust RFC 3174 SHA-1 returning lowercase hex (used only for YouTube's
/// `SAPISIDHASH` request header).
pub fn sha1_hex(input: &[u8]) -> String {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in w[..16].iter_mut().enumerate() {
            let offset = i * 4;
            *word = u32::from_be_bytes([
                chunk[offset],
                chunk[offset + 1],
                chunk[offset + 2],
                chunk[offset + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    format!("{h0:08x}{h1:08x}{h2:08x}{h3:08x}{h4:08x}")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        AccountInfo, Session, logged_out, parse_account_info, parse_session_from_youtube_html,
        sha1_hex,
    };
    use crate::error::CoreError;

    #[test]
    fn sha1_matches_rfc3174_vectors() {
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            sha1_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn session_debug_redacts_cookie_and_computes_sapisidhash() {
        let s = Session::new(
            "SAPISID=secret_sapisid; __Secure-1PAPISID=secret_1p; SID=secret_sid".into(),
            2,
            Some("page_123".into()),
        );
        let dbg = format!("{s:?}");
        assert!(!dbg.contains("secret_sapisid"));
        assert!(!dbg.contains("secret_1p"));
        assert!(!dbg.contains("page_123"));
        assert!(dbg.contains("<redacted>"));

        let auth = s
            .authorization("https://music.youtube.com", 1_700_000_000)
            .unwrap();
        assert!(auth.contains("SAPISIDHASH 1700000000_"));
        assert!(auth.contains("SAPISID1PHASH 1700000000_"));
        assert!(!auth.contains("SAPISID3PHASH"));
        assert!(!auth.contains("secret_sapisid"));

        let headers = s
            .sign_headers("https://music.youtube.com", 1_700_000_000)
            .unwrap();
        assert!(
            headers
                .iter()
                .any(|(k, v)| k == "X-Goog-AuthUser" && v == "2")
        );
        assert!(
            headers
                .iter()
                .any(|(k, v)| k == "X-Goog-PageId" && v == "page_123")
        );
    }

    #[test]
    fn updated_applies_only_valid_youtube_wide_cookies() {
        let s = Session::new("SAPISID=abc; SIDCC=old".into(), 0, None);
        let updated = s
            .updated(
                [
                    "SIDCC=new_val; Domain=.youtube.com; Path=/; HttpOnly",
                    "OTHER=ignored; Domain=.google.com; Path=/",
                    "DELETED=; Domain=.youtube.com; Max-Age=0",
                    "EXPIRED=val; Domain=.youtube.com; Expires=Wed, 01 Jan 2020 00:00:00 GMT",
                    "NEW_COOKIE=hello; Domain=youtube.com; Path=/",
                ],
                2026,
            )
            .expect("should update");
        assert!(updated.cookie.contains("SIDCC=new_val"));
        assert!(updated.cookie.contains("NEW_COOKIE=hello"));
        assert!(!updated.cookie.contains("OTHER="));
        assert!(!updated.cookie.contains("DELETED="));
        assert!(!updated.cookie.contains("EXPIRED="));
    }

    #[test]
    fn parse_session_extracts_brand_channel_index_and_visitor() {
        let html = r#"
            {"USER_SESSION_ID":"u1","datasyncId":"brand99||user1","SESSION_INDEX":"1","VISITOR_DATA":"vis_xyz"}
        "#;
        let session = parse_session_from_youtube_html(
            "SAPISID=s1; SID=s2",
            html,
            &["__Secure-1PSIDTS=rot; Domain=.youtube.com; Path=/".into()],
            2026,
        )
        .unwrap();
        assert_eq!(session.session_index, 1);
        assert_eq!(session.page_id.as_deref(), Some("brand99"));
        assert_eq!(session.visitor_data.as_deref(), Some("vis_xyz"));
        assert!(session.cookie.contains("__Secure-1PSIDTS=rot"));
    }

    #[test]
    fn parse_session_rejects_signed_out_or_missing_sapisid() {
        let err =
            parse_session_from_youtube_html("SAPISID=s1", "<html>logged out</html>", &[], 2026)
                .unwrap_err();
        assert_eq!(err, CoreError::Unauthorized);

        let err = parse_session_from_youtube_html(
            "SID=no_sapisid",
            r#"{"USER_SESSION_ID":"u1"}"#,
            &[],
            2026,
        )
        .unwrap_err();
        assert_eq!(err, CoreError::Unauthorized);
    }

    #[test]
    fn parse_account_info_and_logged_out_detection() {
        let menu = json!({
            "actions": [{
                "openPopupAction": {
                    "popup": {
                        "multiPageMenuRenderer": {
                            "header": {
                                "activeAccountHeaderRenderer": {
                                    "accountName": { "runs": [{ "text": "Test Listener" }] },
                                    "accountPhoto": {
                                        "thumbnails": [
                                            { "url": "https://example.com/small.jpg" },
                                            { "url": "https://example.com/large.jpg" }
                                        ]
                                    }
                                }
                            }
                        }
                    }
                }
            }]
        });
        assert_eq!(
            parse_account_info(&menu).unwrap(),
            AccountInfo {
                name: Some("Test Listener".into()),
                photo_url: Some("https://example.com/large.jpg".into()),
            }
        );

        let out = json!({
            "responseContext": {
                "serviceTrackingParams": [{
                    "service": "GFEEDBACK",
                    "params": [{ "key": "logged_in", "value": "0" }]
                }]
            }
        });
        assert!(logged_out(&out));
    }
}
