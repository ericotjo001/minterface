//! One WebSocket, from its first message to cleanup.
use crate::App;
use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use proto::{Msg, Refusal};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{channel, Receiver};
use tokio::time::{interval, timeout, Instant};

const HELLO_WITHIN: Duration = Duration::from_secs(10);
const PING_EVERY: Duration = Duration::from_secs(15);
/// A silent connection (laptop asleep, network gone) is dropped and its name or seat freed.
const DEAD_AFTER: Duration = Duration::from_secs(40);
/// An introduction takes a few dozen messages; more is abuse aimed at the host.
const VIEWER_MESSAGES: usize = 200;

enum Role {
    Host,
    Viewer(u64),
}

pub async fn serve(mut ws: WebSocket, app: Arc<App>) {
    let hello = match timeout(HELLO_WITHIN, ws.recv()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str::<Msg>(&t).ok(),
        _ => None,
    };
    let (tx, rx) = channel(256);
    let entered = match hello {
        Some(Msg::Host { name, .. } | Msg::View { name }) if !proto::valid_name(&name) => Err(Refusal::BadName),
        Some(Msg::Host { name, seats }) => {
            let seats = seats.clamp(1, app.settings.max_seats);
            let live = Msg::Live { seats, ice: app.settings.ice.clone() };
            let _ = tx.try_send(live);
            app.rooms.open(&name, seats, tx).map(|_| (name, Role::Host))
        }
        Some(Msg::View { name }) => {
            let seat = Msg::Seat { ice: app.settings.ice.clone() };
            app.rooms.join(&name, tx, seat).map(|id| (name, Role::Viewer(id)))
        }
        _ => Err(Refusal::BadRequest),
    };
    match entered {
        Ok((name, role)) => {
            relay(ws, rx, &app, &name, &role).await;
            match role {
                Role::Host => app.rooms.close(&name),
                Role::Viewer(id) => app.rooms.leave(&name, id),
            }
        }
        Err(code) => {
            let _ = ws.send(text(&Msg::Error { code })).await;
            let _ = ws.send(Message::Close(None)).await;
        }
    }
}

fn text(m: &Msg) -> Message {
    Message::Text(serde_json::to_string(m).expect("Msg serialises").into())
}

async fn relay(ws: WebSocket, mut rx: Receiver<Msg>, app: &App, name: &str, role: &Role) {
    let (mut out, mut input) = ws.split();
    let mut ping = interval(PING_EVERY);
    let mut heard = Instant::now();
    let mut count = 0;
    loop {
        let send = tokio::select! {
            m = rx.recv() => match m {
                Some(m) => text(&m),
                None => {
                    // Room gone; Ended was the last message.
                    let _ = out.send(Message::Close(None)).await;
                    return;
                }
            },
            m = input.next() => {
                heard = Instant::now();
                match m {
                    Some(Ok(Message::Text(t))) => match (serde_json::from_str(&t), role) {
                        (Ok(Msg::Signal { id: Some(id), data }), Role::Host) => app.rooms.to_viewer(name, id, data),
                        (Ok(Msg::Signal { data, .. }), Role::Viewer(id)) => {
                            count += 1;
                            if count > VIEWER_MESSAGES {
                                return;
                            }
                            app.rooms.to_host(name, *id, data)
                        }
                        _ => return,
                    },
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => {}
                }
                continue;
            }
            _ = ping.tick() => {
                if heard.elapsed() > DEAD_AFTER {
                    return;
                }
                Message::Ping(Default::default())
            }
        };
        // A peer that has stopped reading must not hold its seat.
        if !matches!(timeout(DEAD_AFTER, out.send(send)).await, Ok(Ok(()))) {
            return;
        }
    }
}
