//! Catches private information in text before viewers see it. It errs on the side of refusing.
use std::net::{Ipv4Addr, Ipv6Addr};

const STREETS: &[&str] = &["street", "st", "road", "rd", "avenue", "ave", "lane", "ln", "drive", "boulevard", "blvd",
                           "apartment", "apt", "strasse", "straße", "rue", "calle", "jalan", "jl", "blk"];

/// What kind of private information `text` seems to hold. `words` are the user's own private
/// words (name, town, school, …).
pub fn find(text: &str, words: &[String]) -> Option<&'static str> {
    let low = text.to_lowercase();
    let tokens: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect();
    if words.iter().any(|w| holds(&low, &tokens, w)) {
        return Some("one of your private words");
    }
    if low.contains('@') || low.contains('＠') {
        return Some("an email address or account name");
    }
    if low.split(|c: char| !c.is_ascii_hexdigit() && c != ':' && c != '.').any(is_ip) {
        return Some("an IP address");
    }
    if is_link(&low) {
        return Some("a link");
    }
    if long_number(&low) {
        return Some("a phone, card or ID number");
    }
    let is_number = |t: &str| t.starts_with(|c: char| c.is_numeric());
    if tokens.iter().enumerate().any(|(i, t)| STREETS.contains(t)
        && tokens[i.saturating_sub(3)..(i + 4).min(tokens.len())].iter().any(|t| is_number(t))) {
        return Some("a street address");
    }
    None
}

/// Whole words always count. From 5 letters on, so does the word hidden in others or spaced out,
/// such as "j o r d a n"; shorter ones would hit ordinary words ("Ann" in "planning").
fn holds(low: &str, tokens: &[&str], word: &str) -> bool {
    let squash = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let word = word.to_lowercase();
    let parts: Vec<&str> = word.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect();
    if parts.is_empty() {
        return false;
    }
    let w = squash(&word);
    tokens.windows(parts.len()).any(|t| t == parts) || (w.chars().count() >= 5 && squash(low).contains(&w))
}

fn is_ip(t: &str) -> bool {
    let t = t.trim_matches('.');
    t.parse::<Ipv4Addr>().is_ok()
        || t.rsplit_once(':').is_some_and(|(ip, _port)| ip.parse::<Ipv4Addr>().is_ok())
        || (t.matches(':').count() >= 2 && t.len() > 4 && t.parse::<Ipv6Addr>().is_ok())
}

/// Whether a web address is just a public IP address, which for a server at home is the host's own.
pub fn shows_ip(server: &str) -> bool {
    let rest = server.trim().split_once("://").map_or(server.trim(), |(_, r)| r);
    let host = rest.split('/').next().unwrap_or("");
    if let Some(v6) = host.strip_prefix('[').and_then(|h| h.split(']').next()) {
        return v6.parse::<Ipv6Addr>().map_or(true, |ip| !ip.is_loopback());
    }
    host.split(':').next().unwrap_or("").parse::<Ipv4Addr>()
        .is_ok_and(|ip| !(ip.is_loopback() || ip.is_private() || ip.is_link_local()))
}

/// "http…", "www.", "x dot com", or letters directly after a dot: "name.com" but not "wait... what".
fn is_link(low: &str) -> bool {
    if low.contains("http") || low.contains("www.") || low.contains("://") || low.contains(" dot com") || low.contains("(dot)") {
        return true;
    }
    let c: Vec<char> = low.chars().collect();
    c.windows(4).any(|w| w[0].is_alphanumeric() && w[1] == '.' && w[2].is_alphabetic() && w[3].is_alphabetic())
}

/// 7 or more digits, ignoring the punctuation people put between them.
fn long_number(low: &str) -> bool {
    let mut digits = 0;
    for c in low.chars() {
        if c.is_numeric() {
            digits += 1;
        } else if !(c.is_whitespace() || "-–.,/()+_*".contains(c)) {
            digits = 0;
        }
        if digits >= 7 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{find, shows_ip};

    #[test]
    fn server_addresses() {
        for bad in ["http://203.0.113.9", "https://203.0.113.9:8080/", "http://[2001:db8::1]:8080"] {
            assert!(shows_ip(bad), "{bad}");
        }
        for ok in ["http://127.0.0.1:8080", "http://192.168.1.5:8080", "http://[::1]:8080", "https://minterface.net", ""] {
            assert!(!shows_ip(ok), "{ok}");
        }
    }

    #[test]
    fn refuses_private_things() {
        let mine = ["Jordan Lee".to_string(), "Ann".into(), "Springfield".into()];
        for t in ["I'm jordan lee!", "JORDAN  LEE", "jordan.lee", "j o r d a n l e e", "ann here", "in Springfield", "springfieldhigh",
                  "me@mail.com", "add @me on there", "192.168.1.20", "it's 8.8.8.8:80", "fe80::1ff:fe23:4567", "see mysite.net",
                  "https://x", "mysite dot com", "+65 9123 4567", "555-12-34", "4111 1111 1111 1111", "born 2001-02-03",
                  "12 Main Street", "blk 123", "jl sudirman 5"] {
            assert!(find(t, &mine).is_some(), "let through: {t}");
        }
    }

    #[test]
    fn lets_ordinary_talk_through() {
        let mine = ["Ann".to_string(), "".into(), " , ".into()];
        for t in ["Hello 1 and 2, welcome!", "wait... what?", "e.g. this one", "planning a banner", "100 viewers", "it's 10:30",
                  "3.5 stars", "best of 2026", "see you at 8 :)", "ratio 1:2", ""] {
            assert_eq!(find(t, &mine), None, "refused: {t}");
        }
    }
}
