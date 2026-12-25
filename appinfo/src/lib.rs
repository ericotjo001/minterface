//! THE one place for the app's identity. The app, `setup` and `xtask` all read it.
//! Change these values for a new project (and keep `EXE` equal to the `[[bin]] name`
//! in app/Cargo.toml — `cargo xtask` checks that). Standard library only.

pub mod config;
pub mod paths;

/// Folder `<NAME>-<label>`, launchers, window class. Letters/digits only.
pub const NAME: &str = "Minterface";
/// `<NAME>-v-<main>-<n>`: bump `<n>` per release; `<main>` only when asked.
pub const VERSION: &str = "v-1-0";
/// Linux .desktop `Comment=`.
pub const DESCRIPTION: &str = "Go live as an avatar, straight from your computer";
/// File name of the program binary (without .exe) = `[[bin]] name` in app/Cargo.toml.
pub const EXE: &str = "minterface";
/// true = terminal program: launchers open it in a terminal window.
/// (Also remove `windows_subsystem = "windows"` in app/src/main.rs.)
pub const CONSOLE: bool = false;

/// Icon: rounded square ICON_BG, ICON_TOP (2 letters/digits) on top, the label's
/// first 2 characters below. Drawn by setup for each label.
pub const ICON_TOP: &str = "MI";
pub const ICON_BG: [u8; 3] = [0xdb, 0xe9, 0xff];
pub const ICON_TOP_COLOR: [u8; 3] = [0x1d, 0x3f, 0x8a];
pub const ICON_BOTTOM_COLOR: [u8; 3] = [0xc2, 0x41, 0x0c];

/// macOS CFBundleIdentifier prefix (+ ".<label>").
pub const BUNDLE_PREFIX: &str = "local.portable.minterface";
/// Linux .desktop `Categories=`.
pub const LINUX_CATEGORIES: &str = "Network;AudioVideo;";
