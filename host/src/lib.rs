//! The host's side of a show, without any UI: tell the server what the avatar looks like and how
//! it moves. Runs on its own thread, so it keeps going while the window is hidden.
use futures_util::{SinkExt, StreamExt};
use proto::{Hands, Look, Motion, Msg, Refusal};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, watch};
use tokio::time::{interval, sleep_until, timeout, Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::Message;

const CONNECT_WITHIN: Duration = Duration::from_secs(15);
/// The server pings every 15 s; longer silence means the connection is dead.
const DEAD_AFTER: Duration = Duration::from_secs(45);
const FRAME: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Connecting,
    Live { address: String, seats: usize, watching: usize },
    /// Over, with a message for the user.
    Failed(String),
}

/// A running show. Dropping it ends the show.
pub struct Show {
    status: Arc<Mutex<Status>>,
    _stop: oneshot::Sender<()>,
}

struct Ctx {
    server: String,
    name: String,
    seats: usize,
    status: Arc<Mutex<Status>>,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Show {
    /// `server` is a web address such as `https://minterface.net`. Whatever is put into `look`
    /// and `motion` is what viewers see. `changed` is called (from another thread) when the status changes.
    pub fn start(server: &str, name: &str, seats: usize, look: watch::Receiver<Look>, motion: watch::Receiver<Motion>,
                 changed: impl Fn() + Send + Sync + 'static) -> Show {
        let status = Arc::new(Mutex::new(Status::Connecting));
        let (stop, stopped) = oneshot::channel::<()>();
        let ctx = Ctx {
            server: server.trim().trim_end_matches('/').to_string(),
            name: name.to_string(),
            seats,
            status: status.clone(),
            changed: Box::new(changed),
        };
        std::thread::spawn(move || {
            let failed = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Err(e) => Some(format!("Could not start: {e}")),
                Ok(rt) => rt.block_on(async {
                    tokio::select! {
                        e = run(&ctx, look, motion) => Some(e),
                        _ = stopped => None,
                    }
                }),
            };
            if let Some(e) = failed {
                ctx.set(Status::Failed(e));
            }
        });
        Show { status, _stop: stop }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
}

impl Ctx {
    fn set(&self, s: Status) {
        *self.status.lock().unwrap() = s;
        (self.changed)();
    }
}

/// https://x → wss://x/ws
fn socket_url(server: &str) -> Option<String> {
    let (scheme, rest) = server.split_once("://")?;
    let ws = match scheme {
        "https" => "wss",
        "http" => "ws",
        _ => return None,
    };
    (!rest.is_empty()).then(|| format!("{ws}://{rest}/ws"))
}

fn refusal(code: Refusal, name: &str) -> String {
    match code {
        Refusal::Taken => format!("Someone is already live as \"{name}\". Choose another name."),
        Refusal::BadName => "Names use 2-24 small letters, digits, '-' or '_'.".into(),
        _ => "The server refused the connection. This app may be out of date.".into(),
    }
}

/// Runs until something ends the show; returns why.
async fn run(ctx: &Ctx, mut look: watch::Receiver<Look>, mut motion: watch::Receiver<Motion>) -> String {
    // rustls panics when it can't tell which provider to use; an error here = already chosen.
    // Deprecated for lacking post-quantum key exchange, but the alternative needs a C toolchain
    // (cmake) on every build machine.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let lost = || "Lost the connection to the server.".to_string();
    let Some(url) = socket_url(&ctx.server) else {
        return "The server address must start with https:// or http://".into();
    };
    // true = send each small message at once
    let ws = match timeout(CONNECT_WITHIN, tokio_tungstenite::connect_async_with_config(url, None, true)).await {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(e)) => return format!("Could not reach {}: {e}", ctx.server),
        Err(_) => return format!("Could not reach {}: no answer", ctx.server),
    };
    let (mut out, mut input) = ws.split();
    let text = |m: &Msg| Message::text(serde_json::to_string(m).expect("Msg serialises"));
    if out.send(text(&Msg::Host { name: ctx.name.clone(), seats: ctx.seats })).await.is_err() {
        return lost();
    }
    look.mark_changed();
    motion.mark_changed();
    let mut pose = None;
    let mut hands = Hands::default();
    let address = format!("{}/p/{}", ctx.server, ctx.name);
    let mut live = None;
    let mut heard = Instant::now();
    let mut tick = interval(FRAME);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            m = input.next() => {
                heard = Instant::now();
                let t = match m {
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return lost(),
                    Some(Ok(_)) => continue,
                };
                let watching = match serde_json::from_str(&t) {
                    Ok(Msg::Live { seats }) => {
                        live = Some(seats);
                        0
                    }
                    Ok(Msg::Watching { n }) => n,
                    Ok(Msg::Error { code }) => return refusal(code, &ctx.name),
                    _ => continue,
                };
                if let Some(seats) = live {
                    ctx.set(Status::Live { address: address.clone(), seats, watching });
                }
            }
            _ = tick.tick(), if live.is_some() => {
                if look.has_changed().unwrap_or(false) {
                    let m = Msg::Look(look.borrow_and_update().clone());
                    if out.send(text(&m)).await.is_err() {
                        return lost();
                    }
                }
                if motion.has_changed().unwrap_or(false) {
                    let now = *motion.borrow_and_update();
                    if pose != Some(now.p) && out.send(text(&Msg::Pose { p: now.p })).await.is_err() {
                        return lost();
                    }
                    if hands != now.h && out.send(text(&Msg::Hands { h: now.h })).await.is_err() {
                        return lost();
                    }
                    pose = Some(now.p);
                    hands = now.h;
                }
            }
            _ = sleep_until(heard + DEAD_AFTER) => return lost(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// https must fail with a message, not a panic, when the other end isn't a TLS server.
    #[test]
    fn https_reports_failure() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || drop(l.accept()));
        let look = Look { character: proto::Character::Neko, colors: [[0; 3]; 4], say: String::new() };
        let show = Show::start(&format!("https://{addr}"), "abc", 1, watch::channel(look).1, watch::channel(Motion::default()).1, || {});
        for _ in 0..100 {
            if let Status::Failed(why) = show.status() {
                assert!(why.starts_with("Could not reach https://"), "{why}");
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("still {:?}", show.status());
    }

    #[test]
    fn socket_urls() {
        assert_eq!(socket_url("https://minterface.net").as_deref(), Some("wss://minterface.net/ws"));
        assert_eq!(socket_url("http://127.0.0.1:8080").as_deref(), Some("ws://127.0.0.1:8080/ws"));
        assert_eq!(socket_url("minterface.net"), None);
        assert_eq!(socket_url("https://"), None);
    }
}
