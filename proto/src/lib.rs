//! What the host app, the server and the viewer page (server/web/viewer.js) say to each other.
//!
//! PRIVACY: this is everything that can leave a host's computer. Keep it to closed types (no free
//! text except `say`), so that no message is able to carry a picture, a file or an address.
pub mod private;

use serde::{Deserialize, Serialize};

/// Biggest message either side accepts.
pub const MAX_MESSAGE: usize = 4 * 1024;
pub const MAX_SAY_CHARS: usize = 100;

/// Over the WebSocket at `/ws`. The first message picks the role: `host` or `view`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Msg {
    /// host → server: go live as `name`.
    Host { name: String, seats: usize },
    /// server → host: you are live. `seats` may be lower than asked for.
    Live { seats: usize },
    /// server → host: seats taken.
    Watching { n: usize },
    /// viewer → server: take a seat at `name`. Viewers send nothing else.
    View { name: String },
    /// host → server → viewers, when it changes.
    Look(Look),
    /// host → server → viewers, up to 20 times a second each, when they change.
    Pose { p: Pose },
    Hands { h: Hands },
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Character {
    Neko,
    Sunny,
    Robot,
    Ghost,
}

impl Character {
    pub const ALL: [Character; 4] = [Character::Neko, Character::Sunny, Character::Robot, Character::Ghost];

    pub fn id(self) -> &'static str {
        match self {
            Character::Neko => "neko",
            Character::Sunny => "sunny",
            Character::Robot => "robot",
            Character::Ghost => "ghost",
        }
    }
}

/// Order of `Look::colors`; the names used in the rigs.
pub const COLORS: [&str; 4] = ["skin", "hair", "eyes", "top"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub character: Character,
    pub colors: [[u8; 3]; 4],
    /// Speech bubble; empty = none.
    pub say: String,
}

impl Look {
    /// What the server passes on: nothing over-long, unprintable or recognisably private,
    /// whatever program sent it.
    pub fn cleaned(mut self) -> Look {
        self.say = self.say.chars().filter(|c| !c.is_control()).take(MAX_SAY_CHARS).collect();
        if private::find(&self.say, &[]).is_some() {
            self.say.clear();
        }
        self
    }
}

/// Whole percentages, -100..=100, in the order of `PARAMS`.
pub type Pose = [i8; 12];

/// Meanings: avatars/RIGS.md. avatars/player.js has the same list.
pub const PARAMS: [&str; 12] =
    ["yaw", "pitch", "roll", "eyeX", "eyeY", "blinkL", "blinkR", "mouth", "smile", "frown", "brow", "wow"];

/// One hand. The real finger lengths could identify someone, so only directions are sent; the
/// avatars have their own proportions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hand {
    /// Wrist, measured from the middle of the face in percent of three face widths.
    pub at: [i8; 2],
    /// Direction of each bone in percent, as seen from the front: 4 per finger from the wrist
    /// out, thumb first. Shorter than 100 = pointing towards or away from the viewer.
    pub b: [[i8; 2]; 20],
}

/// Left and right on screen; None = not visible.
pub type Hands = [Option<Hand>; 2];

/// Everything that moves. The default is facing forward with the hands down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Motion {
    pub p: Pose,
    pub h: Hands,
}

pub fn clamped(p: Pose) -> Pose {
    p.map(|v| v.clamp(-100, 100))
}

pub fn clamped_hands(h: Hands) -> Hands {
    let two = |v: [i8; 2]| v.map(|x| x.clamp(-100, 100));
    h.map(|h| h.map(|h| Hand { at: two(h.at), b: h.b.map(two) }))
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
        assert_eq!(j(&Msg::Pose { p: [1; 12] }), r#"{"t":"pose","p":[1,1,1,1,1,1,1,1,1,1,1,1]}"#);
        let look = Look { character: Character::Neko, colors: [[1, 2, 3]; 4], say: "hi".into() };
        assert_eq!(j(&Msg::Look(look)),
                   r#"{"t":"look","character":"neko","colors":[[1,2,3],[1,2,3],[1,2,3],[1,2,3]],"say":"hi"}"#);
    }

    #[test]
    fn hands_on_the_wire() {
        let hand = Hand { at: [-120, 5], b: [[120, -7]; 20] };
        let h = clamped_hands([None, Some(hand)]);
        let text = serde_json::to_string(&Msg::Hands { h }).unwrap();
        assert!(text.starts_with(r#"{"t":"hands","h":[null,{"at":[-100,5],"b":[[100,-7],"#), "{text}");
        assert_eq!(serde_json::from_str::<Msg>(&text).unwrap(), Msg::Hands { h });
        let widest = Msg::Hands { h: [Some(Hand { at: [-100; 2], b: [[-100; 2]; 20] }); 2] };
        assert!(serde_json::to_string(&widest).unwrap().len() < MAX_MESSAGE);
    }

    #[test]
    fn cleaning() {
        let look = |say: &str| Look { character: Character::Neko, colors: [[0; 3]; 4], say: say.into() }.cleaned().say;
        assert_eq!(look("hi\nthere\u{7}"), "hithere");
        assert_eq!(look(&"é".repeat(500)).chars().count(), MAX_SAY_CHARS);
        assert_eq!(look("mail me: a@b.com"), "");
    }

    #[test]
    fn js_has_the_same_params() {
        let js = include_str!("../../avatars/player.js");
        let list = format!("PARAMS = ['{}']", PARAMS.join("', '"));
        assert!(js.contains(&list), "{list}");
    }
}
