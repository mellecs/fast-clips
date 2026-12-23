#!/bin/sh
# Prueba el atajo y la detección del juego en un servidor X aislado (abre una ventana pequeña un momento).
# Necesita Xephyr: sudo apt install xserver-xephyr
set -eu
cd "$(dirname "$0")/.."
cargo test -p fast-clip-platform --test hotkey_x11 --test game_x11 --no-run
Xephyr :97 -screen 320x200 >/dev/null 2>&1 &
server=$!
trap 'kill $server 2>/dev/null' EXIT
sleep 1
FAST_CLIP_TEST_DISPLAY=:97 cargo test -p fast-clip-platform --test hotkey_x11 --test game_x11 -- --include-ignored
