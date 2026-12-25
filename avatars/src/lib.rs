//! The avatar drawings (rigs/*.json, format in RIGS.md) and the browser code that draws them.
use proto::Character;

pub const PLAYER_JS: &str = include_str!("../player.js");

pub fn rig(c: Character) -> &'static str {
    match c {
        Character::Neko => include_str!("../rigs/neko.json"),
        Character::Sunny => include_str!("../rigs/sunny.json"),
        Character::Robot => include_str!("../rigs/robot.json"),
        Character::Ghost => include_str!("../rigs/ghost.json"),
    }
}
