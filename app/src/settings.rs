//! states/settings.cfg: what the user last entered. Stays on this computer.
use appinfo::{config, paths};
use proto::{Character, COLORS};
use std::path::PathBuf;

/// Until the public server exists, the one started with `cargo run -p server`.
const DEFAULT_SERVER: &str = "http://127.0.0.1:8080";

pub struct Settings {
    pub server: String,
    pub name: String,
    pub seats: usize,
    /// Comma-separated; never shown to viewers.
    pub private: String,
    pub character: Character,
    /// None = the avatar's own colours.
    pub colors: Option<[[u8; 3]; 4]>,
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
        let color = |k: &str| cfg.get(k).and_then(|v| unhex(v));
        let [a, b, c, d] = COLORS.map(color);
        Settings {
            server: text("server", DEFAULT_SERVER),
            name: text("name", ""),
            seats: cfg.get("seats").and_then(|v| v.parse().ok()).unwrap_or(10),
            private: text("private", ""),
            character: Character::ALL.into_iter().find(|c| Some(c.id()) == cfg.get("avatar").map(String::as_str))
                .unwrap_or(Character::Neko),
            colors: (|| Some([a?, b?, c?, d?]))(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let mut cfg = config::load(&file());
        for (k, v) in [
            ("server", self.server.clone()),
            ("name", self.name.clone()),
            ("seats", self.seats.to_string()),
            ("private", self.private.clone()),
            ("avatar", self.character.id().to_string()),
        ] {
            cfg.insert(k.into(), v);
        }
        for (k, v) in COLORS.iter().zip(self.colors.into_iter().flatten()) {
            cfg.insert(k.to_string(), hex(v));
        }
        config::save(&file(), &cfg)
    }

    /// The user's private words, plus this computer's account name, which is often a real name.
    pub fn private_words(&self) -> Vec<String> {
        let account = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).ok()
            .filter(|n| n.chars().count() >= 3 && !["root", "user", "admin", "owner", "guest"].contains(&n.to_lowercase().as_str()));
        self.private.split(',').map(str::to_string).chain(account).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_round_trip() {
        assert_eq!(unhex(&hex([1, 0xab, 255])), Some([1, 0xab, 255]));
        assert_eq!(unhex("12345"), None);
        assert_eq!(unhex("zzzzzz"), None);
    }
}
