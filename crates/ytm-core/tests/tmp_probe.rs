use serde_json::Value;
use std::fs;
use std::sync::Arc;
use ytm_core::{Api, BoxFuture, CoreError, HttpResponse, HttpTransport, MemoryStore};

const PAGE_HTML: &str = include_str!("fixtures/music_page.html");

struct Probe;
impl HttpTransport for Probe {
    fn post_json(
        &self,
        _url: String,
        _headers: Vec<(String, String)>,
        body: Value,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        let path = if body.get("continuation").is_some() {
            "/tmp/opencode/none.json"
        } else {
            match body["browseId"].as_str() {
                Some("FEmusic_home") => "/tmp/opencode/home.json",
                Some("FEmusic_explore") => "/tmp/opencode/explore.json",
                Some("FEmusic_moods_and_genres") => "/tmp/opencode/live_moods.json",
                Some("FEmusic_moods_and_genres_category") => "/tmp/opencode/live_mood.json",
                Some("FEmusic_charts") => "/tmp/opencode/live_charts.json",
                Some("FEmusic_new_releases") => "/tmp/opencode/live_new_releases.json",
                Some("MPREb_91LK9pVGLhy") => "/tmp/opencode/live_album.json",
                Some("VLPLtest") => "/tmp/opencode/live_playlist.json",
                Some("UCtest") => "/tmp/opencode/live_artist.json",
                Some(other) => {
                    eprintln!("other browseId {other}");
                    "/tmp/opencode/home.json"
                }
                None => "/tmp/opencode/home.json",
            }
        };
        let body = fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("read {path}: {e}");
            "{}".into()
        });
        Box::pin(async move {
            Ok(HttpResponse {
                status: 200,
                body,
                set_cookie: vec![],
                final_url: None,
            })
        })
    }
    fn get_text(
        &self,
        _url: String,
        _headers: Vec<(String, String)>,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        Box::pin(async {
            Ok(HttpResponse {
                status: 200,
                body: PAGE_HTML.to_owned(),
                set_cookie: vec![],
                final_url: None,
            })
        })
    }
    fn probe_range(
        &self,
        _url: String,
        _headers: Vec<(String, String)>,
        _s: u64,
        _e: u64,
    ) -> BoxFuture<'_, Result<u16, CoreError>> {
        Box::pin(async { Ok(206) })
    }
}

#[tokio::test]
async fn probe_parse() {
    let api = Api::with_transport(Arc::new(Probe), Arc::new(MemoryStore::new()));
    let h = ytm_core::home(&api, None).await.unwrap();
    println!(
        "HOME chips {} shelves {} cont {:?}",
        h.chips.len(),
        h.shelves.len(),
        h.continuation.is_some()
    );
    for s in &h.shelves {
        let (k, n) = match &s.kind {
            ytm_core::ShelfKind::Cards(c) => ("cards", c.len()),
            ytm_core::ShelfKind::Songs { tracks, .. } => ("songs", tracks.len()),
        };
        println!("  shelf {:?} {k} {n}", s.title);
    }
    for ch in &h.chips {
        println!(
            "  chip {:?} params {} selected {}",
            ch.title,
            ch.params.is_some(),
            ch.selected
        );
    }
    let e = ytm_core::explore(&api).await.unwrap();
    println!(
        "EXPLORE nav {} shelves {} moodgroups {}",
        e.navigation.len(),
        e.shelves.len(),
        e.moods.len()
    );
    for s in &e.shelves {
        println!("  shelf {:?}", s.title);
    }
    for b in &e.navigation {
        println!("  nav {:?} {} {:?}", b.title, b.browse_id, b.params);
    }
    for g in &e.moods {
        println!(
            "  group {:?} {} first {:?} {}",
            g.title,
            g.moods.len(),
            g.moods.first().map(|m| &m.title),
            g.moods.first().map(|m| m.color).unwrap_or(0)
        );
    }
    let m = ytm_core::charts(&api).await.unwrap();
    println!(
        "CHARTS title {:?} sub {:?} shelves {}",
        m.title,
        m.subtitle,
        m.shelves.len()
    );
    for s in &m.shelves {
        let (k, n) = match &s.kind {
            ytm_core::ShelfKind::Cards(c) => ("cards", c.len()),
            ytm_core::ShelfKind::Songs { tracks, .. } => ("songs", tracks.len()),
        };
        println!("  shelf {:?} {k} {n}", s.title);
    }
    let nr = ytm_core::new_releases(&api).await.unwrap();
    println!("NEW title {:?} shelves {}", nr.title, nr.shelves.len());
    for s in &nr.shelves {
        let (k, n) = match &s.kind {
            ytm_core::ShelfKind::Cards(c) => ("cards", c.len()),
            ytm_core::ShelfKind::Songs { tracks, .. } => ("songs", tracks.len()),
        };
        println!(
            "  shelf {:?} {k} {n} first {:?}",
            s.title,
            match &s.kind {
                ytm_core::ShelfKind::Cards(c) => c.first().map(|x| (&x.title, &x.target)),
                _ => None,
            }
        );
    }
    let params = e
        .moods
        .first()
        .and_then(|g| g.moods.first())
        .map(|m| m.params.clone())
        .unwrap();
    let mo = ytm_core::mood(&api, &params).await.unwrap();
    println!("MOOD title {:?} shelves {}", mo.title, mo.shelves.len());
    let al = ytm_core::album(&api, "MPREb_91LK9pVGLhy").await.unwrap();
    println!(
        "ALBUM {:?} sub {:?} tracks {} rel {}",
        al.title,
        al.subtitle,
        al.tracks.len(),
        al.shelves.len()
    );
    if let Some(t) = al.tracks.first() {
        println!(
            "  t {:?} {:?} dur {:?} plays {:?}",
            t.title,
            t.artist_line(),
            t.duration,
            t.plays
        );
    }
    let pl = ytm_core::playlist(&api, "PLtest").await.unwrap();
    println!(
        "PLAYLIST {:?} sub {:?} tracks {} rel {} cont {}",
        pl.title,
        pl.subtitle,
        pl.tracks.len(),
        pl.shelves.len(),
        pl.continuation.is_some()
    );
    if let Some(t) = pl.tracks.first() {
        println!("  t {:?} {:?}", t.title, t.artist_line());
    }
    let ar = ytm_core::artist(&api, "UCtest").await.unwrap();
    println!(
        "ARTIST {:?} sub {:?} desc {:?} tracks {} rel {}",
        ar.title,
        ar.subtitle,
        ar.description.as_deref().map(|s| s.len()),
        ar.tracks.len(),
        ar.shelves.len()
    );
    if let Some(t) = ar.tracks.first() {
        println!("  t {:?} {:?}", t.title, t.artist_line());
    }
}
