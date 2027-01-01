#!/bin/sh
# Baut die Bibliotheken des Blender-Plugins für Linux und Windows.
# Builds the Blender plugin libraries for Linux and Windows (needs mingw-w64).
set -eu
cd "$(dirname "$0")/.."
. packaging/env.sh
lib=blender_plugin/gr2_studio/lib
cargo build --release --lib --no-default-features --target-dir target/plugin
cargo build --release --lib --no-default-features --target-dir target/plugin --target x86_64-pc-windows-gnu
cp target/plugin/release/libgr2_core.so "$lib/"
cp target/plugin/x86_64-pc-windows-gnu/release/gr2_core.dll "$lib/"
