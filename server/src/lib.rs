//! The server: serves the viewer page, hands out seats and passes the avatar from hosts to
//! viewers, so that neither learns the other's IP address.
//!
//! PRIVACY: never log, store or pass on anyone's address.
mod rooms;
mod socket;

use axum::extract::{Path, State, WebSocketUpgrade};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use proto::Character;
use rooms::Rooms;
use std::sync::Arc;

pub const DEFAULT_MAX_SEATS: usize = 10;

pub(crate) struct App {
    pub max_seats: usize,
    pub rooms: Rooms,
}

pub fn router(max_seats: usize) -> Router {
    let app = Arc::new(App { max_seats, rooms: Rooms::default() });
    Router::new()
        .route("/", get(|| async { page(StatusCode::OK, include_str!("../web/home.html")) }))
        .route("/p/{name}", get(room_page))
        .route("/viewer.js", get(|| async { asset("text/javascript", include_str!("../web/viewer.js")) }))
        .route("/player.js", get(|| async { asset("text/javascript", avatars::PLAYER_JS) }))
        .route("/style.css", get(|| async { asset("text/css", include_str!("../web/style.css")) }))
        .route("/avatars/{id}", get(rig))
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

async fn rig(Path(id): Path<String>) -> Response {
    match Character::ALL.into_iter().find(|c| c.id() == id) {
        Some(c) => asset("application/json", avatars::rig(c)),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn upgrade(ws: WebSocketUpgrade, State(app): State<Arc<App>>) -> Response {
    ws.max_message_size(proto::MAX_MESSAGE).on_upgrade(move |s| async move { socket::serve(s, app).await })
}

fn page(status: StatusCode, html: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CONTENT_SECURITY_POLICY,
         "default-src 'self'; connect-src 'self' ws: wss:; base-uri 'none'; form-action 'none'"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    (status, headers, html).into_response()
}

fn asset(kind: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}
