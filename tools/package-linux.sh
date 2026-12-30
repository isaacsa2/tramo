#!/bin/sh
# Builds Tramo and a tar.gz of it in target/package (Linux): the program, its icon, a
# desktop entry to put in ~/.local/share/applications, the README and the tutorial (in docs,
# where the README links it).
set -e
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$(uname -m)" in
  x86_64) ARCH=x64 ;;
  aarch64|arm64) ARCH=arm64 ;;
  *) ARCH=$(uname -m) ;;
esac
cargo build --release --locked
OUT=target/package
NAME="Tramo-$VERSION-linux-$ARCH"
DIR="$OUT/$NAME"
rm -rf "$DIR"
mkdir -p "$DIR/docs"
cp target/release/tramo "$DIR/tramo"
strip "$DIR/tramo" 2>/dev/null || true
cp assets/icons/app/tramo-256.png "$DIR/tramo.png"
cp README.md "$DIR/"
cp docs/TUTORIAL.md "$DIR/docs/"
[ -f LICENSE ] && cp LICENSE "$DIR/"
cat > "$DIR/tramo.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Tramo
Comment=A simple map editor for openOMSI
Exec=tramo %f
Icon=tramo
Terminal=false
Categories=Game;Simulation;
DESKTOP
(cd "$OUT" && rm -f "$NAME.tar.gz" && tar -czf "$NAME.tar.gz" "$NAME")
echo "$OUT/$NAME.tar.gz"
