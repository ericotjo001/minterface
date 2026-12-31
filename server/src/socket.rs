//! One WebSocket, from its first message to its end.
use crate::rooms::{Seat, Stage};
use crate::App;
use axum::extract::ws::{Message, WebSocket};
use proto::{clamped, clamped_hands, Hands, Msg, Refusal};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{interval, sleep, timeout, Instant};

const HELLO_WITHIN: Duration = Duration::from_secs(10);
const PING_EVERY: Duration = Duration::from_secs(15);
/// A silent connection (laptop asleep, network gone) is dropped and its name or seat freed.
const DEAD_AFTER: Duration = Duration::from_secs(40);
/// Viewers get at most this many updates a second, however fast a host sends.
const FRAME: Duration = Duration::from_millis(40);

pub async fn serve(mut ws: WebSocket, app: Arc<App>) {
    let hello = match timeout(HELLO_WITHIN, ws.recv()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str::<Msg>(&t).ok(),
        _ => None,
    };
    let refused = match hello {
        Some(Msg::Host { name, .. } | Msg::View { name })
            if !proto::valid_name(&name) || proto::private::find(&name, &[]).is_some() => Refusal::BadName,
        Some(Msg::Host { name, seats }) => {
            let seats = seats.clamp(1, app.max_seats);
            match app.rooms.open(&name, seats) {
                Ok(stage) => {
                    host(ws, stage, seats).await;
                    return;
                }
                Err(e) => e,
            }
        }
        Some(Msg::View { name }) => match app.rooms.join(&name) {
            Ok(seat) => {
                view(ws, seat).await;
                return;
            }
            Err(e) => e,
        },
        _ => Refusal::BadRequest,
    };
    let _ = send(&mut ws, &Msg::Error { code: refused }).await;
    let _ = ws.send(Message::Close(None)).await;
}

/// None = the connection is over.
async fn send(ws: &mut WebSocket, m: &Msg) -> Option<()> {
    let t = serde_json::to_string(m).expect("Msg serialises");
    raw(ws, Message::Text(t.into())).await
}

async fn raw(ws: &mut WebSocket, m: Message) -> Option<()> {
    timeout(DEAD_AFTER, ws.send(m)).await.ok()?.ok()
}

async fn host(mut ws: WebSocket, mut stage: Stage, seats: usize) -> Option<()> {
    send(&mut ws, &Msg::Live { seats }).await?;
    let mut ping = interval(PING_EVERY);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            m = ws.recv() => {
                heard = Instant::now();
                match m?.ok()? {
                    Message::Text(t) => match serde_json::from_str(&t).ok()? {
                        Msg::Look(l) => stage.scene.send_modify(|s| s.look = Some(Arc::new(l.cleaned()))),
                        Msg::Pose { p } => stage.scene.send_modify(|s| s.motion.p = clamped(p)),
                        Msg::Hands { h } => stage.scene.send_modify(|s| s.motion.h = clamped_hands(h)),
                        _ => return None,
                    },
                    Message::Close(_) => return None,
                    _ => {}
                }
            }
            r = stage.taken.changed() => {
                r.ok()?;
                let n = *stage.taken.borrow_and_update();
                send(&mut ws, &Msg::Watching { n }).await?;
            }
            _ = ping.tick() => {
                if heard.elapsed() > DEAD_AFTER {
                    return None;
                }
                raw(&mut ws, Message::Ping(Default::default())).await?;
            }
        }
    }
}

async fn view(mut ws: WebSocket, mut seat: Seat) -> Option<()> {
    let mut ping = interval(PING_EVERY);
    let mut heard = Instant::now();
    let mut look = None;
    let mut pose = None;
    let mut hands = Hands::default(); // where viewers start
    loop {
        tokio::select! {
            m = ws.recv() => {
                heard = Instant::now();
                if matches!(m?.ok()?, Message::Text(_) | Message::Binary(_) | Message::Close(_)) {
                    return None;
                }
            }
            r = seat.scene.changed() => {
                if r.is_err() {
                    send(&mut ws, &Msg::Ended).await?;
                    return raw(&mut ws, Message::Close(None)).await;
                }
                let scene = seat.scene.borrow_and_update().clone();
                let Some(l) = scene.look else { continue };
                if !look.as_ref().is_some_and(|old| Arc::ptr_eq(old, &l)) {
                    send(&mut ws, &Msg::Look((*l).clone())).await?;
                    look = Some(l);
                }
                let m = scene.motion;
                if pose != Some(m.p) {
                    send(&mut ws, &Msg::Pose { p: m.p }).await?;
                    pose = Some(m.p);
                }
                if hands != m.h {
                    send(&mut ws, &Msg::Hands { h: m.h }).await?;
                    hands = m.h;
                }
                sleep(FRAME).await;
            }
            _ = ping.tick() => {
                if heard.elapsed() > DEAD_AFTER {
                    return None;
                }
                raw(&mut ws, Message::Ping(Default::default())).await?;
            }
        }
    }
}
