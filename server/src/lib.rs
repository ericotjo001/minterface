//! The server: serves the viewer page, hands out seats and introduces viewers to hosts.
//! The avatar itself never passes through here; it goes host → viewer directly.
mod rooms;
mod socket;

use axum::extract::{Path, State, WebSocketUpgrade};
use axum::http::{header, HeaderName, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use proto::IceServer;
use rooms::Rooms;
use std::sync::Arc;

pub struct Settings {
    pub max_seats: usize,
    pub ice: Vec<IceServer>,
}

impl Default for Settings {
    fn default() -> Self {
        let stun = IceServer {
            urls: vec!["stun:stun.l.google.com:19302".into()],
            username: String::new(),
            credential: String::new(),
        };
        Settings { max_seats: 10, ice: vec![stun] }
    }
}

pub(crate) struct App {
    pub settings: Settings,
    pub rooms: Rooms,
}

pub fn router(settings: Settings) -> Router {
    let app = Arc::new(App { settings, rooms: Rooms::default() });
    Router::new()
        .route("/", get(|| async { page(StatusCode::OK, include_str!("../web/home.html")) }))
        .route("/p/{name}", get(room_page))
        .route("/viewer.js", get(|| async { asset("text/javascript", include_str!("../web/viewer.js")) }))
        .route("/avatar.js", get(|| async { asset("text/javascript", include_str!("../web/avatar.js")) }))
        .route("/style.css", get(|| async { asset("text/css", include_str!("../web/style.css")) }))
        .route("/ws", get(upgrade))
        .with_state(app)
}

async fn room_page(Path(name): Path<String>) -> Response {
    if proto::valid_name(&name) {
        page(StatusCode::OK, include_str!("../web/room.html"))
    } else {
        page(StatusCode::NOT_FOUND, include_str!("../web/home.html"))
    }
}

async fn upgrade(ws: WebSocketUpgrade, State(app): State<Arc<App>>) -> Response {
    ws.max_message_size(proto::MAX_MESSAGE).on_upgrade(move |s| socket::serve(s, app))
}

const CSP: HeaderName = header::CONTENT_SECURITY_POLICY;

fn page(status: StatusCode, html: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (CSP, "default-src 'self'; connect-src 'self' ws: wss:; base-uri 'none'; form-action 'none'"),
    ];
    (status, headers, html).into_response()
}

fn asset(kind: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}
