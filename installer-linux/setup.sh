#!/bin/sh
# Linux: run "installer-linux/setup.sh" (or "sh installer-linux/setup.sh").
cd "$(dirname "$0")/.." || exit 1
HERE="$(pwd)"
ARCH="$(uname -m)"; [ "$ARCH" = arm64 ] && ARCH=aarch64
if [ -f "$HERE/bin/linux-$ARCH/setup" ]; then
    chmod +x "$HERE/bin/linux-$ARCH/"* 2>/dev/null   # some unzip tools drop the exec bit
    exec "$HERE/bin/linux-$ARCH/setup" "$@"
fi
cat <<END
This folder doesn't contain the program for this computer (Linux, $ARCH).
Download the file whose name starts with "Minterface-v-" (not "Source code") from
  https://github.com/ericotjo001/minterface/releases/latest
unzip it, and start the installer from the extracted folder.
END
exit 1
