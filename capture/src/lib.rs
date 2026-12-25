//! Camera motion capture. The camera is read by a page in the host's own browser, served from
//! here to this computer only. The page turns each picture into 12 numbers and sends just those.
//!
//! PRIVACY: the camera picture must never leave that page. Three things keep it there:
//! - the page's security policy only lets it connect back to this program (`policy`);
//! - this program only accepts 12 small numbers or "no face" (`read`);
//! - the address is on 127.0.0.1 and holds a random key, so nothing else can open or feed it.
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use proto::{clamped, Pose};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, watch};

/// Facing forward, eyes open: shown whenever there is no face to follow.
pub const NEUTRAL: Pose = [0; 12];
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
    pose: watch::Sender<Pose>,
    tracking: Arc<Mutex<Tracking>>,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Capture {
    /// `files`: the folder resources/face-tracking. Movements go straight into `pose`.
    pub fn start(files: PathBuf, pose: watch::Sender<Pose>, changed: impl Fn() + Send + Sync + 'static) -> Result<Capture, String> {
        if !files.join("face_landmarker.task").is_file() {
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
        let ctx = Arc::new(Ctx { files, port, pose, tracking: tracking.clone(), changed: Box::new(changed) });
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
            ctx.pose.send_replace(NEUTRAL);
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
    fn update(&self, pose: Option<Pose>, now: Tracking) {
        self.pose.send_replace(pose.unwrap_or(NEUTRAL));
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
        "face_landmarker.task" => "application/octet-stream",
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
    ws.max_message_size(256).on_upgrade(move |s| follow(s, ctx))
}

/// `[12 numbers]` or `null` for "no face"; anything else is None.
fn read(text: &str) -> Option<Option<Pose>> {
    serde_json::from_str::<Option<Pose>>(text).ok().map(|p| p.map(clamped))
}

async fn follow(mut ws: WebSocket, ctx: Arc<Ctx>) {
    loop {
        match tokio::time::timeout(SILENT_AFTER, ws.recv()).await {
            Ok(Some(Ok(Message::Text(t)))) => match read(&t) {
                Some(Some(p)) => ctx.update(Some(p), Tracking::Following),
                Some(None) => ctx.update(None, Tracking::NoFace),
                None => break,
            },
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
            Ok(_) => break,
            // Camera not started yet, or the browser is stuck: don't freeze mid-expression.
            Err(_) => {
                if ctx.tracking.lock().unwrap().ne(&Tracking::Waiting) {
                    ctx.update(None, Tracking::Waiting);
                }
            }
        }
    }
    ctx.update(None, Tracking::Waiting);
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::SinkExt;
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message as M};

    #[test]
    fn only_numbers_get_in() {
        assert_eq!(read("[1,2,3,4,5,6,7,8,9,10,-120,120]"), Some(Some([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -100, 100])));
        assert_eq!(read("null"), Some(None));
        for bad in ["[1,2]", "[1,2,3,4,5,6,7,8,9,10,11,12,13]", "\"data:image/png;base64,AAAA\"", "[1.5,2,3,4,5,6,7,8,9,10,11,12]",
                    "{\"p\":[0,0,0,0,0,0,0,0,0,0,0,0]}", "[1,2,3,4,5,6,7,8,9,10,11,300]"] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn only_our_page_can_connect() {
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/face-tracking"));
        let (tx, rx) = watch::channel(NEUTRAL);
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
        page.send(M::text("[50,0,0,0,0,0,0,0,0,0,0,0]")).await.unwrap();
        let wait = || tokio::time::sleep(Duration::from_millis(200));
        wait().await;
        assert_eq!((rx.borrow()[0], cap.tracking()), (50, Tracking::Following));
        page.send(M::text("null")).await.unwrap();
        wait().await;
        assert_eq!((*rx.borrow(), cap.tracking()), (NEUTRAL, Tracking::NoFace));
        page.send(M::text("[50,0,0,0,0,0,0,0,0,0,0,0]")).await.unwrap();
        tokio::time::sleep(SILENT_AFTER * 2).await;
        assert_eq!((*rx.borrow(), cap.tracking()), (NEUTRAL, Tracking::Waiting), "froze when the page went silent");
    }
}
