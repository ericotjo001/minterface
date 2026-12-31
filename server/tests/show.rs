//! Whole shows over real sockets, with raw WebSocket clients as viewers.
use futures_util::{SinkExt, StreamExt};
use host::{Show, Status};
use proto::{Character, Hand, Look, Motion, Msg, Refusal};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn serve(max_seats: usize) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, server::router(max_seats)).await });
    format!("http://{addr}")
}

async fn hello(server: &str, m: Msg) -> Ws {
    let (mut ws, _) = connect_async(format!("{}/ws", server.replace("http", "ws"))).await.unwrap();
    send(&mut ws, &m).await;
    ws
}

async fn send(ws: &mut Ws, m: &Msg) {
    ws.send(Message::text(serde_json::to_string(m).unwrap())).await.unwrap();
}

/// Next message as text; None once the socket is closed.
async fn next_text(ws: &mut Ws) -> Option<String> {
    loop {
        match tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("no message") {
            Some(Ok(Message::Text(t))) => return Some(t.to_string()),
            Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
            Some(Ok(_)) => {}
        }
    }
}

async fn next(ws: &mut Ws) -> Option<Msg> {
    next_text(ws).await.map(|t| serde_json::from_str(&t).unwrap())
}

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for: {what}");
}

fn host_msg(name: &str, seats: usize) -> Msg {
    Msg::Host { name: name.into(), seats }
}

fn view(name: &str) -> Msg {
    Msg::View { name: name.into() }
}

fn error(code: Refusal) -> Option<Msg> {
    Some(Msg::Error { code })
}

fn look(say: &str) -> Look {
    Look { character: Character::Neko, colors: [[1, 2, 3]; 4], say: say.into() }
}

fn show(server: &str, name: &str) -> (Show, watch::Sender<Look>, watch::Sender<Motion>) {
    let (l, p) = (watch::Sender::new(look("")), watch::Sender::new(Motion::default()));
    let s = Show::start(server, name, 3, l.subscribe(), p.subscribe(), || {});
    (s, l, p)
}

#[tokio::test(flavor = "multi_thread")]
async fn avatar_reaches_viewers() {
    let server = serve(10).await;
    let (s, look_tx, motion_tx) = show(&server, "abc");
    let live = |watching| Status::Live { address: format!("{server}/p/abc"), seats: 3, watching };
    until("live", || s.status() == live(0)).await;
    let mut a = hello(&server, view("abc")).await;
    assert_eq!(next(&mut a).await, Some(Msg::Look(look(""))));
    assert_eq!(next(&mut a).await, Some(Msg::Pose { p: [0; 12] }));
    until("one watching", || s.status() == live(1)).await;

    let hands = [Some(Hand { at: [1, 2], b: [[3, 4]; 20] }), None];
    motion_tx.send_replace(Motion { p: [7; 12], h: hands });
    assert_eq!(next(&mut a).await, Some(Msg::Pose { p: [7; 12] }));
    assert_eq!(next(&mut a).await, Some(Msg::Hands { h: hands }));
    motion_tx.send_replace(Motion { p: [7; 12], h: [None; 2] });
    assert_eq!(next(&mut a).await, Some(Msg::Hands { h: [None; 2] }));
    motion_tx.send_replace(Motion { p: [7; 12], h: hands });
    assert_eq!(next(&mut a).await, Some(Msg::Hands { h: hands }));
    look_tx.send_replace(look("hello"));
    assert_eq!(next(&mut a).await, Some(Msg::Look(look("hello"))));
    // Someone arriving later gets the current state at once.
    let mut b = hello(&server, view("abc")).await;
    assert_eq!(next(&mut b).await, Some(Msg::Look(look("hello"))));
    assert_eq!(next(&mut b).await, Some(Msg::Pose { p: [7; 12] }));
    assert_eq!(next(&mut b).await, Some(Msg::Hands { h: hands }));

    drop(a);
    until("one left", || s.status() == live(1)).await;
    drop(s);
    assert_eq!(next(&mut b).await, Some(Msg::Ended));
    assert_eq!(next(&mut b).await, None);
}

/// The promise to hosts and viewers: nothing but the avatar gets through, even from a
/// modified host program, and nobody is told anyone's address.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_private_gets_through() {
    let server = serve(10).await;
    let mut host = hello(&server, host_msg("abc", 5)).await;
    let mut seen_by_host = vec![next_text(&mut host).await.unwrap()];
    let mut v = hello(&server, view("abc")).await;
    seen_by_host.push(next_text(&mut host).await.unwrap());
    // Extra fields, a phone number, an e-mail address, out-of-range movement.
    for t in [r#"{"t":"look","character":"neko","colors":[[1,2,3],[1,2,3],[1,2,3],[1,2,3]],"say":"call 555 123 4567","ip":"203.0.113.9","photo":"AAAA"}"#,
              r#"{"t":"look","character":"neko","colors":[[1,2,3],[1,2,3],[1,2,3],[1,2,3]],"say":"me@mail.com"}"#,
              r#"{"t":"pose","p":[127,-128,0,0,0,0,0,0,0,0,0,0],"photo":"AAAA"}"#] {
        host.send(Message::text(t)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let mut seen = Vec::new();
    while !seen.iter().any(|t: &String| t.contains("[100,-100")) {
        seen.push(next_text(&mut v).await.unwrap());
    }
    let all = seen.join("\n");
    for secret in ["555", "203.0.113.9", "AAAA", "photo", "mail"] {
        assert!(!all.contains(secret), "{secret} got through: {all}");
    }
    assert_eq!(seen_by_host, [r#"{"t":"live","seats":5}"#, r#"{"t":"watching","n":1}"#]);

    // A message that isn't part of the protocol ends the show instead of being passed on.
    host.send(Message::text(r#"{"t":"signal","data":"candidate 203.0.113.9"}"#)).await.unwrap();
    assert_eq!(next(&mut v).await, Some(Msg::Ended));
}

#[tokio::test(flavor = "multi_thread")]
async fn seats_are_limited_and_freed() {
    let server = serve(2).await;
    let mut host = hello(&server, host_msg("abc", 50)).await;
    assert_eq!(next(&mut host).await, Some(Msg::Live { seats: 2 }), "capped by the server");
    send(&mut host, &Msg::Look(look(""))).await;
    let mut a = hello(&server, view("abc")).await;
    let mut b = hello(&server, view("abc")).await;
    for v in [&mut a, &mut b] {
        assert!(matches!(next(v).await, Some(Msg::Look(_))));
        assert!(matches!(next(v).await, Some(Msg::Pose { .. })));
    }
    let mut c = hello(&server, view("abc")).await;
    assert_eq!(next(&mut c).await, error(Refusal::Full));
    assert_eq!(next(&mut c).await, None);

    // A viewer who sends anything is put out, which frees the seat.
    send(&mut a, &Msg::Pose { p: [1; 12] }).await;
    assert_eq!(next(&mut a).await, None);
    let mut d = hello(&server, view("abc")).await;
    assert!(matches!(next(&mut d).await, Some(Msg::Look(_))));

    drop(host);
    assert_eq!(next(&mut b).await, Some(Msg::Ended));
}

#[tokio::test(flavor = "multi_thread")]
async fn names_and_bad_requests() {
    let server = serve(2).await;
    let mut v = hello(&server, view("abc")).await;
    assert_eq!(next(&mut v).await, error(Refusal::Offline));
    for bad in ["../x", "91234567"] {
        let mut h = hello(&server, host_msg(bad, 1)).await;
        assert_eq!(next(&mut h).await, error(Refusal::BadName));
    }
    let mut e = hello(&server, Msg::Ended).await;
    assert_eq!(next(&mut e).await, error(Refusal::BadRequest));

    let first = show(&server, "abc");
    until("live", || matches!(first.0.status(), Status::Live { .. })).await;
    let second = show(&server, "abc");
    until("refused", || matches!(&second.0.status(), Status::Failed(w) if w.contains("already live"))).await;

    // Stopping frees the name.
    drop(first);
    for _ in 0..100 {
        let mut h = hello(&server, host_msg("abc", 1)).await;
        if matches!(next(&mut h).await, Some(Msg::Live { .. })) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("name was never freed");
}
