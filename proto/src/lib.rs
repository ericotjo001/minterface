//! What the host app, the server and the viewer page (server/web/viewer.js) say to each other.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Biggest signaling message either side accepts.
pub const MAX_MESSAGE: usize = 64 * 1024;
pub const MAX_SAY_CHARS: usize = 100;

/// Signaling, over the WebSocket at `/ws`. The first message picks the role: `host` or `view`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Msg {
    /// host → server: go live as `name`.
    Host { name: String, seats: usize },
    /// server → host: you are live. `seats` may be lower than asked for.
    Live { seats: usize, ice: Vec<IceServer> },
    /// server → host: a viewer took / left a seat.
    Join { id: u64 },
    Leave { id: u64 },
    /// viewer → server: take a seat at `name`.
    View { name: String },
    /// server → viewer: seat granted; the host's offer follows.
    Seat { ice: Vec<IceServer> },
    /// Both ways, passed on unread: `{"sdp": …}` or `{"candidate": …}`.
    /// `id` is the viewer; viewers don't send or get it.
    Signal {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u64>,
        data: Value,
    },
    /// server → viewer: the host stopped.
    Ended,
    /// server → either, then the socket closes.
    Error { code: Refusal },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    BadName,
    /// Someone is already live under this name.
    Taken,
    /// Nobody is live under this name.
    Offline,
    /// Every seat is taken.
    Full,
    BadRequest,
}

/// Same shape as the browser's RTCIceServer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IceServer {
    pub urls: Vec<String>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub credential: String,
}

/// The whole avatar, sent host → viewer over the direct data channel. Always the full state,
/// so a lost packet is repaired by the next one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Avatar {
    /// Where it looks, -1..1 (y down).
    pub x: f32,
    pub y: f32,
    /// Mouth, 0 closed .. 1 open.
    pub mouth: f32,
    pub mood: Mood,
    pub skin: [u8; 3],
    pub hair: [u8; 3],
    pub top: [u8; 3],
    /// Speech bubble; empty = none.
    pub say: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mood {
    Calm,
    Happy,
    Surprised,
    Sad,
}

impl Default for Avatar {
    fn default() -> Self {
        Avatar {
            x: 0.0,
            y: 0.0,
            mouth: 0.0,
            mood: Mood::Happy,
            skin: [0xf2, 0xc4, 0x9b],
            hair: [0x4a, 0x2f, 0x27],
            top: [0x2f, 0x7f, 0x79],
            say: String::new(),
        }
    }
}

/// Names are part of the address `/p/<name>`: 2-24 of a-z, 0-9, '-', '_'.
pub fn valid_name(n: &str) -> bool {
    (2..=24).contains(&n.len())
        && n.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for ok in ["abc", "a1", "my-show_2"] {
            assert!(valid_name(ok), "{ok}");
        }
        for bad in ["", "a", "Abc", "a b", "../x", "é1", "aaaaaaaaaaaaaaaaaaaaaaaaa"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    /// viewer.js depends on these exact shapes.
    #[test]
    fn wire_format() {
        let j = |m: &Msg| serde_json::to_string(m).unwrap();
        assert_eq!(j(&Msg::View { name: "abc".into() }), r#"{"t":"view","name":"abc"}"#);
        assert_eq!(j(&Msg::Error { code: Refusal::Full }), r#"{"t":"error","code":"full"}"#);
        assert_eq!(j(&Msg::Signal { id: None, data: 1.into() }), r#"{"t":"signal","data":1}"#);
        assert_eq!(j(&Msg::Ended), r#"{"t":"ended"}"#);
    }
}
