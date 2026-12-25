//! The direct connection to one viewer.
use crate::Watching;
use proto::{Avatar, IceServer, Msg};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc::UnboundedSender, watch};
use tokio::time::{interval, MissedTickBehavior};
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_init::RTCDataChannelInit;
use webrtc::data_channel::data_channel_state::RTCDataChannelState;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice_transport::ice_candidate::RTCIceCandidateInit;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const FRAME: Duration = Duration::from_millis(50);
/// Resend an unchanged avatar this often (frames), in case the last change got lost.
const REPEAT: u32 = 10;
/// Skip frames for a viewer whose connection can't keep up.
const MAX_BACKLOG: usize = 16 * 1024;

pub struct Peer(Arc<RTCPeerConnection>);

impl Peer {
    /// Offers a connection to viewer `id`; the rest happens through `signal`.
    pub async fn connect(id: u64, ice: &[IceServer], tx: UnboundedSender<Msg>, avatar: watch::Receiver<Avatar>, watching: Watching) -> Result<Peer> {
        let ice_servers = ice.iter().map(|s| RTCIceServer {
            urls: s.urls.clone(),
            username: s.username.clone(),
            credential: s.credential.clone(),
        }).collect();
        let pc = APIBuilder::new().build()
            .new_peer_connection(RTCConfiguration { ice_servers, ..Default::default() }).await?;
        let pc = Arc::new(pc);

        let candidates = tx.clone();
        pc.on_ice_candidate(Box::new(move |c| {
            if let Some(c) = c.and_then(|c| c.to_json().ok()) {
                let _ = candidates.send(Msg::Signal { id: Some(id), data: json!({ "candidate": c }) });
            }
            Box::pin(async {})
        }));

        // Like live video: a late frame is useless, so don't resend or wait for it.
        let lossy = RTCDataChannelInit { ordered: Some(false), max_retransmits: Some(0), ..Default::default() };
        let dc = pc.create_data_channel("avatar", Some(lossy)).await?;
        let weak = Arc::downgrade(&dc);
        dc.on_open(Box::new(move || {
            if let Some(dc) = weak.upgrade() {
                tokio::spawn(stream(dc, avatar, watching));
            }
            Box::pin(async {})
        }));

        let offer = pc.create_offer(None).await?;
        // Sent before set_local_description, so it precedes our candidates.
        tx.send(Msg::Signal { id: Some(id), data: json!({ "sdp": offer }) })?;
        pc.set_local_description(offer).await?;
        Ok(Peer(pc))
    }

    pub async fn signal(&self, mut data: Value) -> Result<()> {
        if let Some(c) = data.get_mut("candidate") {
            self.0.add_ice_candidate(serde_json::from_value::<RTCIceCandidateInit>(c.take())?).await?;
        } else if let Some(s) = data.get_mut("sdp") {
            self.0.set_remote_description(serde_json::from_value::<RTCSessionDescription>(s.take())?).await?;
        }
        Ok(())
    }

    pub fn close(self) {
        tokio::spawn(async move { self.0.close().await });
    }
}

async fn stream(dc: Arc<RTCDataChannel>, mut avatar: watch::Receiver<Avatar>, watching: Watching) {
    let _counted = watching.add();
    let mut tick = interval(FRAME);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    avatar.mark_changed();
    let mut idle = 0;
    loop {
        tick.tick().await;
        if dc.ready_state() != RTCDataChannelState::Open {
            return;
        }
        idle += 1;
        if !(avatar.has_changed().unwrap_or(false) || idle >= REPEAT) || dc.buffered_amount().await > MAX_BACKLOG {
            continue;
        }
        idle = 0;
        let text = serde_json::to_string(&*avatar.borrow_and_update()).expect("Avatar serialises");
        if dc.send_text(text).await.is_err() {
            return;
        }
    }
}
