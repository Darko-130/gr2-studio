# GR2 Studio

**English** · [Deutsch](README.de.md)

View and play GR2 files and exchange them with Blender. Runs on Linux and Windows.

![Program window](shots/main.png)

- 3D view with animations, textures, wireframe and skeleton
- Browse all data inside a GR2 file
- Save as GR2 (version 7) or as GLB for Blender
- Blender add-on for import and export (Blender 3.6 or newer, 64-bit Linux and Windows)

The program's interface is currently in German.

## Run

Needs [Rust](https://rustup.rs).

```bash
cargo run --release
```

`cargo run --release -- --help` lists the commands that work without a window.

## Blender add-on

In the program, choose "Plugin einrichten …" (set up add-on) or "Plugin als ZIP …" (save add-on as ZIP).
Then enable "GR2 Studio" in Blender under Edit > Preferences > Add-ons.

To rebuild the add-on's libraries for Linux and Windows (needs mingw-w64):

```bash
./packaging/plugin-libs.sh
```

## Build the AppImage

Needs `mksquashfs`. The result is placed in `dist/`.

```bash
./packaging/appimage.sh
```

## Tests

```bash
cargo test
```

## More

File format and the source of each value: [MECHANICS.md](MECHANICS.md)

`packaging/runtime-x86_64` comes from [AppImage/type2-runtime](https://github.com/AppImage/type2-runtime) (MIT license).

This is an independent project and is not affiliated with the makers of Granny 3D or Blender.
