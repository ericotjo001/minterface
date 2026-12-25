# Minterface

Go live as an avatar from your own computer. Viewers open an address in their browser, take a
seat, and receive your avatar **directly from you**. The server only introduces you to each other.

## Install (Windows, macOS, Linux)
1. Download `Minterface-v-X-Y.zip` from [Releases](../../releases/latest) and unzip it.
2. Start the installer for your computer:
   - **Windows**: double-click `installer-windows\setup.bat`
   - **macOS**: double-click `installer-macos/setup.command` (first time: right-click → Open)
   - **Linux**: run `sh installer-linux/setup.sh`
3. Answer the questions: a label (default `00`) and where to put the folder (default: Desktop).
4. Open the folder and start `Minterface-<label>` from there.

**Update**: run the newer installer with the same label and location. The program is replaced and
your data in `states/` is kept. Different labels are independent copies side by side.

Linux needs the usual desktop libraries (`libxkbcommon-x11`, `libGL`/`libEGL`).

## Use
Enter a name, the number of seats and the server's address, then press **Go live** and share the
address shown. The avatar looks at your mouse; keys 1-4 change its mood, Space moves its mouth, and
text you enter in **Say** appears as a speech bubble.

There is no public server yet: someone has to run one, see the last section. The default address
`http://127.0.0.1:8080` only works for a server on your own computer.

**Privacy**: connections are direct, so you and your viewers can see each other's IP address.

## Try it from the source code
```
cargo run -p server     # terminal 1: http://127.0.0.1:8080
cargo run -p app        # terminal 2: go live as "abc", then open http://127.0.0.1:8080/p/abc
```
