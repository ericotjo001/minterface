# How to go live

There are two ways. **YouTube** (or Twitch) works today. **Your own site** needs a server first.

## On YouTube

Minterface draws your avatar, and the free program [OBS](https://obsproject.com) sends it to YouTube.

### Once
1. **YouTube:** open [youtube.com](https://www.youtube.com), choose **Create → Go live** and confirm
   your phone number. The first time, YouTube can take up to 24 hours to allow it.
2. **OBS:** install it, then **Settings → Stream → YouTube → Connect account**.
3. **Minterface:** choose an avatar and **Open stream window**. It shows only the avatar on a plain
   background. Don't minimise it, or OBS can't see it. It may be behind other windows.
4. **OBS:** under **Sources** press **+ → Window Capture** (macOS: **macOS Screen Capture**, method
   **Window**) and pick **Minterface stream**. Black picture on Windows? Set the capture method to
   **Windows 10 (1903 and up)**.
5. **OBS:** right-click the source → **Filters → + → Chroma Key** and choose the background colour. It
   disappears. If parts of the avatar disappear too, choose another background in Minterface.
6. **OBS:** add whatever belongs behind the avatar, such as a picture or a game, below it in the list.

### Every time
1. In Minterface choose **Camera** and press **Start camera** in the page that opens. Keep the page
   open. Or use **Mouse and keys**.
2. Check the picture in OBS: exactly that goes out.
3. Press **Start Streaming** in OBS. For a first try, set the stream to **Unlisted**, so only people
   with the link can watch.

You don't need **Go live** in Minterface for this. That button is for your own site.

### Stay private
Minterface only looks after its own windows. In OBS and YouTube it's up to you:
- **Capture single windows, never the whole screen.** Notifications, tabs and file names give people away.
- **Sound:** OBS records your microphone and all computer sound unless you mute them. People can
  recognise a voice. Mute **Mic/Aux** and **Desktop Audio** in OBS if that matters.
- **Your channel:** its name, picture, address, old videos and comments are public. Use a separate
  channel without your real name.
- Text you type into OBS or YouTube isn't checked for your private words. **Say** in Minterface is.

## On your own site

Viewers open an address like `https://your-site/p/abc`, take a seat and see your avatar.

1. Rent a small server from a hosting provider. **Not at home:** the address would lead to you.
2. Get a domain name, with private contact details.
3. Run `minterface-server` there behind HTTPS. See "Running the server" in
   [CLAUDE.md](https://github.com/ericotjo001/minterface/blob/main/CLAUDE.md).
4. In Minterface enter `https://your-site` as the server and press **Go live**.

Not there yet: sound, accounts (anyone can take a free name) and payments.
