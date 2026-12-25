//! The host's side of a show, without any UI: talk to the server, connect to each viewer
//! directly and keep sending them the avatar. Runs on its own thread.
mod peer;

use futures_util::{SinkExt, StreamExt};
use peer::Peer;
use proto::{Avatar, Msg, Refusal};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

const CONNECT_WITHIN: Duration = Duration::from_secs(15);
/// The server pings every 15 s; longer silence means the connection is dead.
const DEAD_AFTER: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Connecting,
    Live { address: String, seats: usize },
    /// Over, with a message for the user.
    Failed(String),
}

/// A running show. Dropping it ends the show.
pub struct Show {
    status: Arc<Mutex<Status>>,
    watching: Arc<AtomicUsize>,
    avatar: watch::Sender<Avatar>,
    _stop: oneshot::Sender<()>,
}

impl Show {
    /// `server` is a web address such as `https://minterface.net`. `changed` is called
    /// (from another thread) when the status or the number of viewers changes.
    pub fn start(server: &str, name: &str, seats: usize, avatar: Avatar, changed: impl Fn() + Send + Sync + 'static) -> Show {
        let status = Arc::new(Mutex::new(Status::Connecting));
        let watching = Arc::new(AtomicUsize::new(0));
        let (avatar_tx, avatar_rx) = watch::channel(avatar);
        let (stop, stopped) = oneshot::channel::<()>();
        let ctx = Ctx {
            server: server.trim().trim_end_matches('/').to_string(),
            name: name.to_string(),
            seats,
            status: status.clone(),
            avatar: avatar_rx,
            watching: Watching { count: watching.clone(), changed: Arc::new(changed) },
        };
        std::thread::spawn(move || {
            let failed = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
                Err(e) => Some(format!("Could not start: {e}")),
                Ok(rt) => rt.block_on(async {
                    tokio::select! {
                        e = run(&ctx) => Some(e),
                        _ = stopped => None,
                    }
                }),
            };
            if let Some(e) = failed {
                ctx.set(Status::Failed(e));
            }
        });
        Show { status, watching, avatar: avatar_tx, _stop: stop }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    /// Viewers receiving the avatar right now.
    pub fn watching(&self) -> usize {
        self.watching.load(Ordering::Relaxed)
    }

    pub fn set_avatar(&self, a: &Avatar) {
        self.avatar.send_if_modified(|cur| {
            let differs = cur != a;
            if differs {
                *cur = a.clone();
            }
            differs
        });
    }
}

#[derive(Clone)]
pub(crate) struct Watching {
    count: Arc<AtomicUsize>,
    changed: Arc<dyn Fn() + Send + Sync>,
}

/// Counts one viewer for as long as it lives.
pub(crate) struct Watcher(Watching);

impl Watching {
    pub fn add(&self) -> Watcher {
        self.count.fetch_add(1, Ordering::Relaxed);
        (self.changed)();
        Watcher(self.clone())
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.count.fetch_sub(1, Ordering::Relaxed);
        (self.0.changed)();
    }
}

struct Ctx {
    server: String,
    name: String,
    seats: usize,
    status: Arc<Mutex<Status>>,
    avatar: watch::Receiver<Avatar>,
    watching: Watching,
}

impl Ctx {
    fn set(&self, s: Status) {
        *self.status.lock().unwrap() = s;
        (self.watching.changed)();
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
async fn run(ctx: &Ctx) -> String {
    // rustls panics when it can't tell which provider to use; an error here = already chosen.
    // Deprecated for lacking post-quantum key exchange, but the alternative needs a C toolchain
    // (cmake) on every build machine, and webrtc uses ring anyway.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let lost = || "Lost the connection to the server.".to_string();
    let Some(url) = socket_url(&ctx.server) else {
        return "The server address must start with https:// or http://".into();
    };
    let ws = match timeout(CONNECT_WITHIN, tokio_tungstenite::connect_async(url)).await {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(e)) => return format!("Could not reach {}: {e}", ctx.server),
        Err(_) => return format!("Could not reach {}: no answer", ctx.server),
    };
    let (mut out, mut input) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Msg>();
    let _ = tx.send(Msg::Host { name: ctx.name.clone(), seats: ctx.seats });
    let mut ice = Vec::new();
    let mut peers: HashMap<u64, Peer> = HashMap::new();
    loop {
        tokio::select! {
            Some(m) = rx.recv() => {
                let t = serde_json::to_string(&m).expect("Msg serialises");
                if out.send(Message::text(t)).await.is_err() {
                    return lost();
                }
            }
            m = timeout(DEAD_AFTER, input.next()) => {
                let t = match m {
                    Ok(Some(Ok(Message::Text(t)))) => t,
                    Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) | Err(_) => return lost(),
                    Ok(Some(Ok(_))) => continue,
                };
                match serde_json::from_str(&t) {
                    Ok(Msg::Live { seats, ice: i }) => {
                        ice = i;
                        ctx.set(Status::Live { address: format!("{}/p/{}", ctx.server, ctx.name), seats });
                    }
                    Ok(Msg::Error { code }) => return refusal(code, &ctx.name),
                    // One viewer's trouble must not end the show: their page reports it.
                    Ok(Msg::Join { id }) => {
                        if let Ok(p) = Peer::connect(id, &ice, tx.clone(), ctx.avatar.clone(), ctx.watching.clone()).await {
                            peers.insert(id, p);
                        }
                    }
                    Ok(Msg::Leave { id }) => {
                        if let Some(p) = peers.remove(&id) {
                            p.close();
                        }
                    }
                    Ok(Msg::Signal { id: Some(id), data }) => {
                        if let Some(p) = peers.get(&id) {
                            let _ = p.signal(data).await;
                        }
                    }
                    _ => {}
                }
            }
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
        let show = Show::start(&format!("https://{addr}"), "abc", 1, Avatar::default(), || {});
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
