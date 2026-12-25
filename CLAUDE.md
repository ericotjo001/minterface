# CLAUDE.md — Minterface

Hosts run a desktop app and go live as an avatar. Viewers open `<server>/p/<name>`, take one of a
limited number of seats and receive the avatar **directly from the host** (WebRTC data channel).
The server only serves the page, counts seats and passes on the introductions. Paid features are
meant to sit on the server. Built from the RustFolderApp kit: the installer (`setup/`,
`installer-*/`, `xtask/`) is finished; don't rewrite it unless asked.

## How a show works
1. Host → `/ws`: `host {name, seats}`; the server answers `live` (seats capped at its own maximum).
2. Viewer → `/ws`: `view {name}`; the server answers `seat`, or `error` (`offline`, `full`, …), and
   sends the host `join {id}`.
3. The host offers a connection; SDP and candidates travel as `signal`. The server never reads them.
4. The full `Avatar` goes over an unordered, no-retransmit channel: up to 20 times a second when it
   changes, twice a second when it doesn't. Loss is repaired by the next message.
5. A viewer's WebSocket **is** the seat: closing it frees the seat and the host drops the peer.

Rules: avatar data never goes through the server. `proto` is the wire format; `server/web/viewer.js`
must match it. `app/src/face.rs` and `server/web/avatar.js` draw the same shapes: change both.
Everyone sees each other's IP address; keep telling users so on both sides.

## Running the server
`cargo build --release -p server` → `target/release/minterface-server`. Settings (environment):
`MINTERFACE_BIND` (default `127.0.0.1:8080`), `MINTERFACE_MAX_SEATS` (default 10), `MINTERFACE_ICE`
(JSON list of STUN/TURN servers; default Google's public STUN). It speaks plain HTTP: put an HTTPS
proxy that passes WebSockets in front. Shows live in memory; run one instance.

## Not there yet
- Accounts: a name belongs to whoever is live with it. Needed before payments.
- TURN relay: some networks (often mobile) can't connect directly without one.
- Voice, payments, moderation/reporting, connection limits per IP address.

## Hard rules
- `appinfo`, `setup` and `xtask` stay **std only** (no crates): setup must build anywhere, fast,
  with no system libraries. The app (`app/`) may use any crates (they are compiled in; the user
  installs nothing).
- Every path comes from `appinfo::paths` (`root()`, `states_dir()`, `resources_dir()`), never the CWD.
- The program binary is never written at runtime; everything the app writes goes in `states/`
  (kept on update). Never write outside the main folder except user-chosen files, OS launchers
  the user agreed to in setup, and the copy setup makes.
- Read-only data shipped with the app goes in `resources/` (copied into releases and installs).
- Keep modules small (~400 lines).

## Versioning
Releases are named `<NAME>-v-<main>-<n>` (`appinfo::VERSION`, e.g. `v-1-0`). For every new
release bump only `<n>` (v-1-1, v-1-2, …); bump `<main>` only when the user says so.
Release file: `dist/<NAME>-v-<main>-<n>.zip` → extracts to `<NAME>-v-<main>-<n>/`.

## Installer behaviour (already implemented — keep it)
1. The release zip holds prebuilt binaries per platform: `bin/<os>-<arch>/<EXE>` + `setup`
   (`windows-x86_64`, `macos-aarch64`, `macos-x86_64`, `linux-x86_64`, …). The user unzips it and
   starts the installer for their OS: `installer-windows/setup.bat` (double-click),
   `installer-macos/setup.command` (double-click; first time right-click → Open; it removes the
   quarantine flag from the folder), `installer-linux/setup.sh`. Each runs `bin/<plat>/setup`
   (ARM falls back to the x86_64 build).
2. `setup` (console prompts; scripted: `--yes --label L --dest DIR --here --extra/--no-extra`):
   - **Label** (default `00` or the current one): several copies can coexist; it names the folder
     `<NAME>-<label>`, the launchers, the window class, and the icon shows its first 2 characters.
   - **Location** (default Desktop; `.` = keep here). Setup copies the folder to
     `<location>/<NAME>-<label>` with **only this platform's program** (no setup binary, no other
     platforms, no `installer-*`, no dev files: `install::SKIP_TOP`).
   - Extra shortcuts: Windows Start menu + Desktop (default yes); Linux applications menu (default no).
3. **Update in place**: pointing a newer installer at an existing `<NAME>-<label>` replaces `bin/`
   (old one moved aside first — fails cleanly if that copy is running on Windows — and restored if
   copying fails) and **keeps `states/`**.
4. Writes `states/install.cfg` (label, version, platform), the labelled icons (`states/icons/`:
   PNG 16–512, ICO, ICNS, SVG, `icon-64.rgba` for the window icon; pure Rust in `setup/src/icon.rs`
   from the font atlas `glyphs.bin`) and launchers in the main folder:
   - Windows: `<NAME>-<label>.lnk` (PowerShell WScript.Shell, label icon) + `.bat`.
   - macOS: `<NAME>-<label>.app` (Info.plist, icns, shell script exec'ing `bin/<plat>/<EXE>`).
   - Linux: `<NAME>-<label>.desktop` (+ `.sh`), `StartupWMClass=<NAME>-<label>`.
   With `CONSOLE = true` they open a terminal (Windows console exe, `open -a Terminal`, `Terminal=true`).
5. Finish: a short message ("installed in …" / "updated, data kept") and "Open the folder now?
   [Y/n]"; the console window closes by itself on success (pauses on errors).

## Folder layout
```
<repo>/                        main folder during development
├── CLAUDE.md, README.md       (CLAUDE.md and all sources are dev-only: not in the zip/installs)
├── Cargo.toml                 workspace
├── appinfo/src/lib.rs         identity — edit this;  paths.rs, config.rs (shared helpers)
├── app/                       the host's window (egui): main.rs, face.rs (preview), settings.rs
├── host/                      the host's side of a show, no UI: signaling client + WebRTC (lib.rs, peer.rs)
├── proto/                     messages shared by host, server and viewer page; the Avatar; name rules
├── server/                    the server (never in the zip): rooms.rs (seats), socket.rs, web/ (viewer page)
├── setup/src/                 the installer: main.rs install.rs launchers.rs icon.rs deflate.rs glyphs.bin
├── xtask/                     cargo xtask build | release
├── installer-windows/setup.bat  installer-macos/setup.command  installer-linux/setup.sh
├── resources/                 optional read-only data (create when needed)
├── states/README.txt          runtime data folder (only the README is shipped)
└── .github/workflows/release.yml   builds all OSes + the zip; a tag publishes it

Release zip Minterface-v-X-Y/:  README.md, installer-*/, bin/<plat>/{minterface,setup}, states/README.txt, resources/
Installed  Minterface-<label>/: README.md, bin/<plat>/minterface, states/, resources/, Minterface-<label>.* launchers
```

## Building releases
- This OS only: `cargo xtask release` → `dist/<NAME>-<VERSION>.zip` (bin/ for this platform).
- Several targets from one machine (if their toolchains/linkers exist):
  `cargo xtask release --target x86_64-pc-windows-msvc --target ...`.
- All OSes: push a tag `v-X-Y` (also publishes the zip under Releases) or run the **release** workflow on GitHub (Actions tab); download the
  `release-zip` artifact. Binaries built elsewhere can be merged: `cargo xtask build --out DIR` on
  each machine, then `cargo xtask release --no-build --collect DIR1 --collect DIR2`.
- Linux binaries are built on ubuntu-22.04 (older glibc = runs on more distros). macOS binaries are
  unsigned: the installer removes the quarantine flag; the user confirms right-click → Open once.

## Testing
- `cargo test --workspace` and `cargo clippy --workspace --all-targets`; cross-check other OSes:
  `rustup target add x86_64-pc-windows-gnu aarch64-apple-darwin` then
  `cargo check --target <triple> -p setup -p app -p xtask -p server`.
  Windows also needs `gcc-mingw-w64-x86-64`. The macOS check of app/server only works on a Mac or
  in the release workflow (`ring` compiles C with Apple's compiler).
- Linux/headless: `cargo xtask release`, unzip to a temp dir, then
  `sh <unzipped>/installer-linux/setup.sh --yes --label t1 --dest <tmp>` → check `<tmp>/<NAME>-t1/`
  has `bin/<plat>/<EXE>` (no setup), `states/install.cfg`, `states/icons/`, launchers, and NO
  `installer-*`. Put a file into its `states/`, run the same command again → it says "updated" and
  the file is still there. Start the app with `<NAME>-t1.sh` (`xvfb-run -a` without a display).
- Windows/macOS: ask the user to run the installer and report the final message.
