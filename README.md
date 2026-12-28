# Minterface

Go live as an animated avatar that copies your face and hands, down to the fingers. Viewers open an address in their browser and
take a seat. They see the avatar, never you.

![Four avatars: Neko, Sunny, Robot and Ghost](https://raw.githubusercontent.com/ericotjo001/minterface/main/docs/avatars.png)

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
1. Enter a stage name (not your real one), your **private words** (real name, town, school, …) and
   the server's address.
2. Choose an avatar (Neko, Sunny, Robot or Ghost) and its colours.
3. Choose how it moves:
   - **Camera**: a page opens in your browser. Press **Start camera** and look straight ahead for a
     moment. The avatar then copies your head, eyes, mouth, expressions, hands and fingers. Use Chrome, Edge or
     Firefox, and keep the page open.
   - **Mouse and keys**: it looks at the mouse. Keys 1-4 set the mood, 5-8 raise the hands (wave,
     peace, point, cheer), Space moves the mouth.
4. Press **Go live** and share the address shown. Text you enter in **Say** appears as a speech bubble.

**Streaming on YouTube or Twitch?** Use **Open stream window** and follow [go-live.md](go-live.md).

There is no public server yet: someone has to run one, see the last section. The default address
`http://127.0.0.1:8080` only works for a server on your own computer.

## What viewers can and can't learn
- **Your face and room: never sent.** The camera picture stays in the page on your computer and isn't
  even shown there. Only plain numbers (head turn, blink, smile, direction of each finger bone, …) leave it. The
  size and proportions of your hands aren't included: avatars have their own.
- **Your IP address: hidden.** Viewers and hosts only connect to the server, never to each other. The
  server doesn't log or pass on addresses, but whoever runs it could see them, as with any website.
- **Text: checked before it is shown.** Your private words, your computer's account name, phone
  numbers, e-mail and street addresses, links and IP addresses are refused.
- **Your voice: not sent.** Minterface has no sound.
- **Streaming with OBS:** the stream window shows only the avatar and its speech bubble. What else OBS
  sends, such as your microphone, is up to you: see [go-live.md](go-live.md).

What no program can do is stop you from telling people: a stage name you use elsewhere, or a hint the
text check doesn't recognise, can still give you away.

**Running the server yourself?** Not from home: its address would lead viewers to you. Use a hosting
provider and a domain name registered with private contact details.

## Try it from the source code
```
cargo run -p server     # terminal 1: http://127.0.0.1:8080
cargo run -p app        # terminal 2: go live as "abc", then open http://127.0.0.1:8080/p/abc
```

Face tracking by [Google MediaPipe](https://github.com/google-ai-edge/mediapipe) (Apache License 2.0).
