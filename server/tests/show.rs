//! Whole shows over real sockets, with raw WebSocket clients as viewers.
//! No STUN: everything stays on this machine.
use futures_util::{SinkExt, StreamExt};
use host::{Show, Status};
use proto::{Avatar, Msg, Refusal};
use serde_json::json;
use server::{router, Settings};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};
use webrtc::api::APIBuilder;
use webrtc::peer_connection::configuration::RTCConfiguration;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn serve(max_seats: usize) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, router(Settings { max_seats, ice: vec![] })).await });
    format!("http://{addr}")
}

async fn hello(server: &str, m: Msg) -> Ws {
    let (mut ws, _) = connect_async(format!("{}/ws", server.replace("http", "ws"))).await.unwrap();
    send(&mut ws, m).await;
    ws
}

async fn send(ws: &mut Ws, m: Msg) {
    ws.send(Message::text(serde_json::to_string(&m).unwrap())).await.unwrap();
}

/// Next protocol message; None once the socket is closed.
async fn next(ws: &mut Ws) -> Option<Msg> {
    loop {
        match tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("no message") {
            Some(Ok(Message::Text(t))) => return Some(serde_json::from_str(&t).unwrap()),
            Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
            Some(Ok(_)) => {}
        }
    }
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

#[tokio::test(flavor = "multi_thread")]
async fn avatar_reaches_a_viewer_directly() {
    let server = serve(10).await;
    let show = Show::start(&server, "abc", 3, Avatar::default(), || {});
    until("live", || matches!(show.status(), Status::Live { .. })).await;
    assert_eq!(show.status(), Status::Live { address: format!("{server}/p/abc"), seats: 3 });

    let mut ws = hello(&server, view("abc")).await;
    assert_eq!(next(&mut ws).await, Some(Msg::Seat { ice: vec![] }));
    let pc = Arc::new(APIBuilder::new().build().new_peer_connection(RTCConfiguration::default()).await.unwrap());
    let (got_tx, mut got) = mpsc::unbounded_channel::<Avatar>();
    pc.on_data_channel(Box::new(move |dc| {
        let tx = got_tx.clone();
        dc.on_message(Box::new(move |m| {
            let _ = tx.send(serde_json::from_slice(&m.data).unwrap());
            Box::pin(async {})
        }));
        Box::pin(async {})
    }));
    let (cand_tx, mut cands) = mpsc::unbounded_channel();
    pc.on_ice_candidate(Box::new(move |c| {
        if let Some(c) = c {
            let _ = cand_tx.send(json!({ "candidate": c.to_json().unwrap() }));
        }
        Box::pin(async {})
    }));
    let first = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            tokio::select! {
                Some(data) = cands.recv() => send(&mut ws, Msg::Signal { id: None, data }).await,
                a = got.recv() => return a.unwrap(),
                m = next(&mut ws) => {
                    let Some(Msg::Signal { id: None, data }) = m else { panic!("unexpected {m:?}") };
                    if let Some(c) = data.get("candidate") {
                        pc.add_ice_candidate(serde_json::from_value(c.clone()).unwrap()).await.unwrap();
                    } else {
                        pc.set_remote_description(serde_json::from_value(data["sdp"].clone()).unwrap()).await.unwrap();
                        let answer = pc.create_answer(None).await.unwrap();
                        send(&mut ws, Msg::Signal { id: None, data: json!({ "sdp": answer }) }).await;
                        pc.set_local_description(answer).await.unwrap();
                    }
                }
            }
        }
    }).await.expect("no avatar arrived");
    assert_eq!(first, Avatar::default());
    assert_eq!(show.watching(), 1);

    let changed = Avatar { say: "hello".into(), x: 0.5, ..Avatar::default() };
    show.set_avatar(&changed);
    tokio::time::timeout(Duration::from_secs(5), async { while got.recv().await.unwrap() != changed {} })
        .await.expect("change never arrived");

    // The viewer leaving is noticed.
    drop(ws);
    until("nobody watching", || show.watching() == 0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn seats_are_limited_and_freed() {
    let server = serve(2).await;
    let mut host = hello(&server, host_msg("abc", 50)).await;
    assert_eq!(next(&mut host).await, Some(Msg::Live { seats: 2, ice: vec![] }), "capped by the server");
    let mut a = hello(&server, view("abc")).await;
    let mut b = hello(&server, view("abc")).await;
    assert!(matches!(next(&mut a).await, Some(Msg::Seat { .. })));
    assert!(matches!(next(&mut b).await, Some(Msg::Seat { .. })));
    let mut c = hello(&server, view("abc")).await;
    assert_eq!(next(&mut c).await, error(Refusal::Full));
    assert_eq!(next(&mut c).await, None);

    drop(a);
    while !matches!(next(&mut host).await, Some(Msg::Leave { .. })) {}
    let mut d = hello(&server, view("abc")).await;
    assert!(matches!(next(&mut d).await, Some(Msg::Seat { .. })));

    drop(host);
    assert_eq!(next(&mut b).await, Some(Msg::Ended));
    assert_eq!(next(&mut b).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn names_and_bad_requests() {
    let server = serve(2).await;
    let mut v = hello(&server, view("abc")).await;
    assert_eq!(next(&mut v).await, error(Refusal::Offline));
    let mut h = hello(&server, host_msg("../x", 1)).await;
    assert_eq!(next(&mut h).await, error(Refusal::BadName));
    let mut e = hello(&server, Msg::Ended).await;
    assert_eq!(next(&mut e).await, error(Refusal::BadRequest));

    let show = Show::start(&server, "abc", 1, Avatar::default(), || {});
    until("live", || matches!(show.status(), Status::Live { .. })).await;
    let second = Show::start(&server, "abc", 1, Avatar::default(), || {});
    until("refused", || matches!(&second.status(), Status::Failed(w) if w.contains("already live"))).await;

    // Stopping frees the name.
    drop(show);
    for _ in 0..100 {
        let mut h = hello(&server, host_msg("abc", 1)).await;
        if matches!(next(&mut h).await, Some(Msg::Live { .. })) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("name was never freed");
}

#[tokio::test(flavor = "multi_thread")]
async fn signals_only_reach_the_right_people() {
    let server = serve(5).await;
    let mut host = hello(&server, host_msg("abc", 5)).await;
    next(&mut host).await;
    let (mut a, mut b) = (hello(&server, view("abc")).await, hello(&server, view("abc")).await);
    next(&mut a).await;
    next(&mut b).await;
    let (Some(Msg::Join { .. }), Some(Msg::Join { .. })) = (next(&mut host).await, next(&mut host).await) else { panic!() };
    // A viewer claiming to be someone else is still labelled with its own id.
    send(&mut a, Msg::Signal { id: Some(999), data: json!("from a") }).await;
    let Some(Msg::Signal { id: Some(id), data }) = next(&mut host).await else { panic!() };
    assert_eq!(data, json!("from a"));
    assert_ne!(id, 999);
    send(&mut host, Msg::Signal { id: Some(id), data: json!("to a") }).await;
    assert_eq!(next(&mut a).await, Some(Msg::Signal { id: None, data: json!("to a") }));
    assert!(tokio::time::timeout(Duration::from_millis(300), b.next()).await
        .map_or(true, |m| matches!(m, Some(Ok(Message::Ping(_))))), "b must not see a's signals");
}
