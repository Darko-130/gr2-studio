#!/bin/sh
# Baut dist/GR2-Studio-x86_64.AppImage mit icon/gr2-studio.svg als Symbol.
# runtime-x86_64 ist der Startteil von github.com/AppImage/type2-runtime.
set -eu
cd "$(dirname "$0")/.."
. packaging/env.sh
cargo build --release --bin gr2-studio
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
chmod 755 "$dir"
install -Dm755 target/release/gr2-studio "$dir/usr/bin/gr2-studio"
install -Dm644 icon/gr2-studio.svg "$dir/usr/share/icons/hicolor/scalable/apps/gr2-studio.svg"
install -Dm644 packaging/gr2-studio.desktop "$dir/usr/share/applications/gr2-studio.desktop"
cp icon/gr2-studio.svg packaging/gr2-studio.desktop "$dir/"
ln -s gr2-studio.svg "$dir/.DirIcon"
ln -s usr/bin/gr2-studio "$dir/AppRun"
mkdir -p dist
out=dist/GR2-Studio-x86_64.AppImage
mksquashfs "$dir" "$dir.squashfs" -root-owned -noappend -comp zstd -quiet -no-progress
cat packaging/runtime-x86_64 "$dir.squashfs" > "$out.neu"
rm "$dir.squashfs"
chmod +x "$out.neu"
mv "$out.neu" "$out"
echo "Fertig: $out"
