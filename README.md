# GR2 Studio

**English** · [Deutsch](README.de.md)

View and play GR2 files and exchange them with Blender. Runs on Linux and Windows.

![GR2 Studio showing a Metin2 warrior](shots/warrior.jpg)

- 3D view with animations, textures, wireframe and skeleton
- Browse all data inside a GR2 file
- Save as GR2 (version 7) or as GLB for Blender
- Blender add-on for import and export (Blender 3.6 or newer, 64-bit Linux and Windows)

The program's interface is currently in German.

## Screenshots

| | |
|---|---|
| ![Metin2 Sura with several animations loaded](shots/sura.jpg)<br>Metin2 Sura with several animations loaded | ![Metin2 Ninja running](shots/ninja.jpg)<br>Metin2 Ninja running |
| ![Metin2 Shaman](shots/shaman.jpg)<br>Metin2 Shaman | ![Metin2 fire tiger running](shots/tiger.jpg)<br>Metin2 fire tiger running |
| ![Metin2 lion](shots/lion.jpg)<br>Metin2 lion | ![Metin2 horse](shots/horse.jpg)<br>Metin2 horse |
| ![Texture with the mesh layout on top](shots/texture.jpg)<br>Texture with the mesh layout on top | ![Skeleton, bone names and wireframe](shots/skeleton.jpg)<br>Skeleton, bone names and wireframe |
| ![The included sample figure](shots/main.png)<br>The included sample figure | |

The Metin2 models and textures only appear in these pictures. They are not part of this repository and belong to their respective owners.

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

This is an independent project and is not affiliated with the makers of Granny 3D or Blender. The same applies to Metin2 and its publishers.
