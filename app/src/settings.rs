//! states/settings.cfg: what the user last entered.
use appinfo::{config, paths};
use proto::Avatar;
use std::path::PathBuf;

/// Until the public server exists, the one started with `cargo run -p server`.
const DEFAULT_SERVER: &str = "http://127.0.0.1:8080";

pub struct Settings {
    pub server: String,
    pub name: String,
    pub seats: usize,
    pub avatar: Avatar,
}

fn file() -> PathBuf {
    paths::states_dir().join("settings.cfg")
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
}

fn unhex(s: &str) -> Option<[u8; 3]> {
    let n = (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok())??;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

impl Settings {
    pub fn load() -> Settings {
        let cfg = config::load(&file());
        let text = |k: &str, default: &str| cfg.get(k).cloned().unwrap_or_else(|| default.into());
        let colour = |k: &str, default| cfg.get(k).and_then(|v| unhex(v)).unwrap_or(default);
        let d = Avatar::default();
        Settings {
            server: text("server", DEFAULT_SERVER),
            name: text("name", ""),
            seats: cfg.get("seats").and_then(|v| v.parse().ok()).unwrap_or(10),
            avatar: Avatar { skin: colour("skin", d.skin), hair: colour("hair", d.hair), top: colour("top", d.top), ..d },
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let mut cfg = config::load(&file());
        for (k, v) in [
            ("server", self.server.clone()),
            ("name", self.name.clone()),
            ("seats", self.seats.to_string()),
            ("skin", hex(self.avatar.skin)),
            ("hair", hex(self.avatar.hair)),
            ("top", hex(self.avatar.top)),
        ] {
            cfg.insert(k.into(), v);
        }
        config::save(&file(), &cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_round_trip() {
        assert_eq!(unhex(&hex([1, 0xab, 255])), Some([1, 0xab, 255]));
        assert_eq!(unhex("12345"), None);
        assert_eq!(unhex("zzzzzz"), None);
    }
}
