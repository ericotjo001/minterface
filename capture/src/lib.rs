//! Camera motion capture. The camera is read by a page in the host's own browser, served from
//! here to this computer only. The page turns each picture into a few whole numbers (12 for the head and face, 42 per hand)
//! and sends just those.
//!
//! PRIVACY: the camera picture must never leave that page. Three things keep it there:
//! - the page's security policy only lets it connect back to this program (`policy`);
//! - this program only accepts those small numbers, nothing else (`read`);
//! - the address is on 127.0.0.1 and holds a random key, so nothing else can open or feed it.
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use proto::{clamped, clamped_hands, Hands, Motion, Pose};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, watch};

/// The page reports about 30 times a second.
const SILENT_AFTER: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracking {
    /// The page isn't open or its camera isn't on yet.
    Waiting,
    NoFace,
    Following,
}

/// Runs until dropped; the page then turns the camera off.
pub struct Capture {
    url: String,
    tracking: Arc<Mutex<Tracking>>,
    _stop: oneshot::Sender<()>,
}

struct Ctx {
    files: PathBuf,
    port: u16,
    motion: watch::Sender<Motion>,
    tracking: Arc<Mutex<Tracking>>,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Capture {
    /// `files`: the folder resources/face-tracking. Movements go straight into `motion`.
    pub fn start(files: PathBuf, motion: watch::Sender<Motion>, changed: impl Fn() + Send + Sync + 'static) -> Result<Capture, String> {
        if !["face_landmarker.task", "hand_landmarker.task"].iter().all(|f| files.join(f).is_file()) {
            return Err("The face tracking files are missing. Install Minterface again.".into());
        }
        let mut key = [0u8; 16];
        getrandom::fill(&mut key).map_err(|e| format!("Could not start the camera page: {e}"))?;
        let key: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let fail = |e: std::io::Error| format!("Could not start the camera page: {e}");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(fail)?;
        listener.set_nonblocking(true).map_err(fail)?;
        let port = listener.local_addr().map_err(fail)?.port();
        let tracking = Arc::new(Mutex::new(Tracking::Waiting));
        let ctx = Arc::new(Ctx { files, port, motion, tracking: tracking.clone(), changed: Box::new(changed) });
        let app = Router::new()
            .route(&format!("/{key}/"), get(index))
            .route(&format!("/{key}/ws"), get(upgrade))
            .route(&format!("/{key}/{{file}}"), get(file))
            .with_state(ctx.clone());
        let (stop, stopped) = oneshot::channel::<()>();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(fail)?;
        std::thread::spawn(move || {
            rt.block_on(async {
                let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
                tokio::select! {
                    _ = axum::serve(listener, app) => {}
                    _ = stopped => {}
                }
            });
            drop(rt); // closes the page's connection
            ctx.motion.send_replace(Motion::default());
        });
        Ok(Capture { url: format!("http://127.0.0.1:{port}/{key}/"), tracking, _stop: stop })
    }

    /// For the host's own browser. Anyone on this computer who has it could move the avatar.
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn tracking(&self) -> Tracking {
        *self.tracking.lock().unwrap()
    }
}

impl Ctx {
    fn update(&self, motion: Motion, now: Tracking) {
        self.motion.send_replace(motion);
        *self.tracking.lock().unwrap() = now;
        (self.changed)();
    }
}

fn policy(port: u16) -> String {
    format!("default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; worker-src 'self'; \
             connect-src 'self' ws://127.0.0.1:{port}; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
}

fn reply(ctx: &Ctx, kind: &'static str, body: impl IntoResponse) -> Response {
    ([
        (header::CONTENT_TYPE, kind.to_string()),
        (header::CONTENT_SECURITY_POLICY, policy(ctx.port)),
        (header::REFERRER_POLICY, "no-referrer".into()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
        (header::CACHE_CONTROL, "no-store".into()),
    ], body).into_response()
}

async fn index(State(ctx): State<Arc<Ctx>>) -> Response {
    reply(&ctx, "text/html; charset=utf-8", include_str!("../web/index.html"))
}

async fn file(State(ctx): State<Arc<Ctx>>, Path(name): Path<String>) -> Response {
    let kind = match name.as_str() {
        "capture.js" => return reply(&ctx, "text/javascript", include_str!("../web/capture.js")),
        "ticker.js" => return reply(&ctx, "text/javascript", include_str!("../web/ticker.js")),
        "style.css" => return reply(&ctx, "text/css", include_str!("../web/style.css")),
        "vision_bundle.mjs" | "vision_wasm_internal.js" => "text/javascript",
        "vision_wasm_internal.wasm" => "application/wasm",
        "face_landmarker.task" | "hand_landmarker.task" => "application/octet-stream",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match tokio::fs::read(ctx.files.join(name)).await {
        Ok(data) => reply(&ctx, kind, data),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn upgrade(State(ctx): State<Arc<Ctx>>, headers: HeaderMap, ws: WebSocketUpgrade) -> Response {
    let ours = format!("http://127.0.0.1:{}", ctx.port);
    if headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) != Some(&ours) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(proto::MAX_MESSAGE).on_upgrade(move |s| follow(s, ctx))
}

/// What the page sends. `p` is null when there is no face.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    p: Option<Pose>,
    h: Hands,
}

/// None = not a report, or more than one.
fn read(text: &str) -> Option<(Motion, Tracking)> {
    let r: Report = serde_json::from_str(text).ok()?;
    let seen = r.p.is_some() || r.h.iter().any(Option::is_some);
    let motion = Motion { p: clamped(r.p.unwrap_or_default()), h: clamped_hands(r.h) };
    Some((motion, if seen { Tracking::Following } else { Tracking::NoFace }))
}

async fn follow(mut ws: WebSocket, ctx: Arc<Ctx>) {
    loop {
        match tokio::time::timeout(SILENT_AFTER, ws.recv()).await {
            Ok(Some(Ok(Message::Text(t)))) => match read(&t) {
                Some((motion, tracking)) => ctx.update(motion, tracking),
                None => break,
            },
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
            Ok(_) => break,
            // Camera not started yet, or the browser is stuck: don't freeze mid-expression.
            Err(_) => {
                if ctx.tracking.lock().unwrap().ne(&Tracking::Waiting) {
                    ctx.update(Motion::default(), Tracking::Waiting);
                }
            }
        }
    }
    ctx.update(Motion::default(), Tracking::Waiting);
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::SinkExt;
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message as M};

    #[test]
    fn only_numbers_get_in() {
        let bones = vec!["[1,-120]"; 20].join(",");
        let hand = format!(r#"{{"at":[5,6],"b":[{bones}]}}"#);
        let (m, t) = read(&format!(r#"{{"p":[1,2,3,4,5,6,7,8,9,10,-120,120],"h":[null,{hand}]}}"#)).unwrap();
        assert_eq!((m.p, t), ([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -100, 100], Tracking::Following));
        assert_eq!((m.h[0], m.h[1].unwrap().b[19]), (None, [1, -100]));
        assert_eq!(read(r#"{"p":null,"h":[null,null]}"#), Some((Motion::default(), Tracking::NoFace)));
        for bad in ["null", "[1,2]", r#"{"p":[1,2],"h":[null,null]}"#, r#""data:image/png;base64,AAAA""#,
                    r#"{"p":null,"h":[null,null],"photo":"AAAA"}"#, r#"{"p":null,"h":[null,null,null]}"#,
                    r#"{"p":null,"h":[null,{"at":[1,2],"b":[[1,2]]}]}"#, r#"{"p":[1.5,2,3,4,5,6,7,8,9,10,11,12],"h":[null,null]}"#,
                    r#"{"p":[300,2,3,4,5,6,7,8,9,10,11,12],"h":[null,null]}"#,
                    &format!(r#"{{"p":null,"h":[null,{}]}}"#, hand.replace("{", r#"{"name":"x","#))] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn only_our_page_can_connect() {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/face-tracking"));
        let (tx, rx) = watch::channel(Motion::default());
        let cap = Capture::start(dir, tx, || {}).unwrap();
        let origin = cap.url().rsplitn(3, '/').nth(2).unwrap().to_string();
        let request = |url: &str, origin: Option<&str>| {
            let mut r = url.replace("http", "ws").into_client_request().unwrap();
            if let Some(o) = origin {
                r.headers_mut().insert("origin", o.parse().unwrap());
            }
            r
        };
        let ws = format!("{}ws", cap.url());
        assert!(connect_async(request(&ws, None)).await.is_err());
        assert!(connect_async(request(&ws, Some("https://evil.example"))).await.is_err());
        assert!(connect_async(request(&format!("{origin}/ws"), Some(&origin))).await.is_err(), "without the key");

        let (mut page, _) = connect_async(request(&ws, Some(&origin))).await.unwrap();
        page.send(M::text(r#"{"p":[50,0,0,0,0,0,0,0,0,0,0,0],"h":[null,null]}"#)).await.unwrap();
        let wait = || tokio::time::sleep(Duration::from_millis(200));
        wait().await;
        assert_eq!((rx.borrow().p[0], cap.tracking()), (50, Tracking::Following));
        page.send(M::text(r#"{"p":null,"h":[null,null]}"#)).await.unwrap();
        wait().await;
        assert_eq!((*rx.borrow(), cap.tracking()), (Motion::default(), Tracking::NoFace));
        page.send(M::text(r#"{"p":[50,0,0,0,0,0,0,0,0,0,0,0],"h":[null,null]}"#)).await.unwrap();
        tokio::time::sleep(SILENT_AFTER * 2).await;
        assert_eq!((*rx.borrow(), cap.tracking()), (Motion::default(), Tracking::Waiting), "froze when the page went silent");
    }
}
