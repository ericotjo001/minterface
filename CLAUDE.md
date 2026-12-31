# CLAUDE.md — Minterface

Hosts run a desktop app and go live as an avatar moved by their face and hands (camera) or mouse. Viewers open
`<server>/p/<name>`, take one of a limited number of seats and see the avatar in their browser. Paid
features are meant to sit on the server. Built from the RustFolderApp kit: the installer (`setup/`,
`installer-*/`, `xtask/`) is finished; don't rewrite it unless asked.

## Privacy rules (the point of the product; never weaken them)
- **No direct connections** between hosts and viewers (no WebRTC): they reveal IP addresses. All
  goes through the server, which must never log, store or pass on an address.
- **The camera picture never leaves the capture page** and is never displayed, not even to the host
  (they may be sharing their screen). `capture/src/lib.rs` lists what enforces this: the page's
  security policy, a parser that accepts only a fixed set of small whole numbers, and a random key in a 127.0.0.1 address.
  MediaPipe contains a usage-log address; the policy blocks it. Don't show camera names either.
- **`proto` is everything that can leave a host.** Closed types only; `say` is the only free text. It
  is checked in the app (`proto::private::find`, with the user's private words) and again on the server.
  The server parses and re-writes every message, so extra fields can't pass through.
- **Hands: directions only.** Real finger lengths could identify someone, so the capture page divides them
  away and the avatars have their own proportions.
- **The stream window (`app/src/stream.rs`) shows only the avatar and its speech bubble.** Nothing else, ever.
- Private words and settings stay in `states/`.
- Say in user-facing text what is protected; don't promise anonymity beyond that.

## How a show works
1. Host → `/ws`: `host {name, seats}`; the server answers `live` (seats capped at its own maximum) and
   then `watching {n}` as seats fill.
2. The host sends `look` (avatar, colours, speech) when it changes, and `pose` (12 whole numbers) and
   `hands` (per hand a position and 20 bone directions, or null) up to 20 times a second, only when they change.
3. Viewer → `/ws`: `view {name}`, and nothing after that. The server answers with the newest `look`,
   `pose` and `hands`, or `error` (`offline`, `full`, …). Slow viewers skip some. A viewer costs roughly
   1-3 KB/s, and up to about 10 KB/s while hands move.
4. A viewer's WebSocket **is** the seat.
5. Camera: app starts `capture` → opens its page in the host's browser → MediaPipe (face and hands) →
   numbers → written straight into the `motion` channel, so it works while the window is hidden. No face =
   resting pose. Sides are as on screen (mirrored): the host's left hand is the avatar's hand on the left.

Avatars are data (`avatars/rigs/*.json`, format in `avatars/RIGS.md`), drawn by `avatars/player.js` in
browsers and `app/src/player.rs` and `hand.rs` in the app: change both together. A test checks every rig.

## Running the server
`cargo build --release -p server` → `target/release/minterface-server`. Settings (environment):
`MINTERFACE_BIND` (default `127.0.0.1:8080`) and `MINTERFACE_MAX_SEATS` (default 10). It speaks plain
HTTP: put an HTTPS proxy that passes WebSockets in front, with its access log off. Shows live in memory;
run one instance.

## Not there yet
- Accounts: a name belongs to whoever is live with it. Needed before payments.
- Voice (a voice can identify someone: needs a warning or a voice changer), payments,
  moderation/reporting, connection limits.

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
├── CLAUDE.md, README.md, go-live.md   (CLAUDE.md and all sources are dev-only: not in the zip/installs)
├── Cargo.toml                 workspace
├── appinfo/src/lib.rs         identity — edit this;  paths.rs, config.rs (shared helpers)
├── app/                       the host's window (egui): main.rs, picture.rs (avatar on screen), player.rs + hand.rs
│                              (drawing), stream.rs (window for OBS), mouse.rs, settings.rs
├── host/                      the host's connection to the server, no UI
├── capture/                   camera page + the local server for it
├── avatars/                   rigs/*.json, gestures.json (keyboard hands), player.js, RIGS.md
├── proto/                     messages between host, server and viewer page; private.rs (text check)
├── server/                    the server (never in the zip): rooms.rs (seats), socket.rs, web/ (viewer page)
├── setup/src/                 the installer: main.rs install.rs launchers.rs icon.rs deflate.rs glyphs.bin
├── xtask/                     cargo xtask build | release
├── installer-windows/setup.bat  installer-macos/setup.command  installer-linux/setup.sh
├── resources/face-tracking/   MediaPipe library and models (shipped)
├── states/README.txt          runtime data folder (only the README is shipped)
└── .github/workflows/release.yml   builds all OSes + the zip; a tag publishes it

Release zip Minterface-v-X-Y/:  README.md, go-live.md, installer-*/, bin/<plat>/{minterface,setup}, states/README.txt, resources/
Installed  Minterface-<label>/: README.md, go-live.md, bin/<plat>/minterface, states/, resources/, Minterface-<label>.* launchers
```

## Building releases
- This OS only: `cargo xtask release` → `dist/<NAME>-<VERSION>.zip` (bin/ for this platform).
- Several targets from one machine (if their toolchains/linkers exist):
  `cargo xtask release --target x86_64-pc-windows-msvc --target ...`.
- All OSes: **merging a pull request into `main` publishes** `appinfo::VERSION` under Releases if it has
  no release yet, so bump `VERSION` in the pull request that should ship. Commits pushed straight to
  `main` never publish; keep it that way: a release is the owner's decision, made by merging. A tag
  `v-X-Y` also publishes; running the **release** workflow by hand only builds (`release-zip` artifact).
- Binaries built elsewhere can be merged: `cargo xtask build --out DIR` on each machine, then
  `cargo xtask release --no-build --collect DIR1 --collect DIR2`.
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
